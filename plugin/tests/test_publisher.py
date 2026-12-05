import importlib.util
import base64
import hashlib
import os
import socket
import sqlite3
import struct
import subprocess
import sys
import unittest
import urllib.request
import json
import secrets
import tempfile
import time
from contextlib import closing
from pathlib import Path
from types import ModuleType, SimpleNamespace
from unittest.mock import MagicMock, patch
from uuid import uuid4

class PublisherTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        phbot = ModuleType("phBot")
        me = dict(server="Legion", name="Blade", level=51, region=12, hp=100,
                  current_exp=20, max_exp=100, job_name="Fixture",job_level=5,job_type="Hunter",job_current_exp=110,job_max_exp=200,kill_count=32, account_id=17, account="private-fixture")
        slots = [None] * 16
        slots[6] = dict(name="Dao", model=4108, plus=7, servername="ITEM_CH_BLADE_10_A", durability=98)
        slots[13] = dict(name="HP potion", model=8, servername="ITEM_ETC_HP_POTION_01", quantity=19)
        fixtures = {
            "get_config_dir": str(self.root), "get_character_data": me,
            "get_inventory": {"items": slots, "size": 16}, "get_profile": "Default",
            "get_training_area": {"name": "Field", "radius": 35, "pick_radius":30, "x": 129.25, "y": -5, "region": -17}, "get_zone_name": "Zone",
            "get_party": {1: {"name": "Blade"}, 2: {"name": "Bard"}},
            "get_active_skills": {4: {"name": "Shield"}},
            "get_mastery": {3: {"name": "Fire", "level": 51}},
            "get_monsters": {5: {"name": "Wolf", "x":10, "y":20, "region":-17, "hidden":"omit"}, 6: {"name": "Wolf"}},
            "get_storage": {"size": 1, "items": [{"name": "Stored potion", "quantity": 1}], "gold": 1000},
            "log": None, "start_bot": True, "stop_bot": True,
        }
        for name, result in fixtures.items():
            setattr(phbot, name, MagicMock(return_value=result))
        spec = importlib.util.spec_from_file_location("phbot_sroster", Path(__file__).resolve().parents[1] / "Sroster.py")
        self.plugin = importlib.util.module_from_spec(spec)
        with patch.dict("sys.modules", phBot=phbot):
            spec.loader.exec_module(self.plugin)
        self.plugin.websocket = None
        self.token = "sroster_" + secrets.token_urlsafe(32)
        (self.root / "credential").write_text(self.token)
        self.config = {"endpoint": "https://local.example/v1/report", "token_file": "credential",
                       "characters": [{"server": "Legion", "name": "Blade"}]}
        self.plugin.CONFIG.write_text(json.dumps(self.config))

    def scripted_measurement_publisher(self):
        # Projection fixtures feed exact reads on a synthetic one-second detail clock.
        self.enterContext(patch.object(self.plugin, "LIVE_MEASUREMENT_SECONDS", 0))
        self.enterContext(patch.object(self.plugin, "LIVE_DETAIL_SECONDS", 1))
        return self.plugin.LiveMeasurementPublisher()

    def test_party_return_requires_same_job_recent_action_and_current_process(self):
        plugin = self.plugin
        cfg = self.root / "Config"
        cfg.mkdir()
        folder = self.root / "LegionControl" / "OvernightParty"
        folder.mkdir(parents=True)
        report = {"name":"Blade", "profile":"LegionOvernight", "at":120}
        def write(name, value):
            (folder/name).write_text(json.dumps(value), encoding="utf-8")
        write("member-Blade.json", {"writer":os.getpid(),"name":"Blade","at":119})
        write("native-Blade.json", {"city_action":[100,"return"],"city_at":114})
        write("plan.json", {"bank":{"id":100,"shoppers":{"Other":{"repair":25}}},"reason":"unrelated changing plan text"})
        line = b"[10:20:30] Returning to town due to plugin"
        with patch.object(plugin, "CONFIG", cfg / "Sroster.json"):
            self.assertEqual(plugin.GoldLog().gameplay_line(line,report,[],{}),
                             {"kind":"return_to_town_plugin","label":"party_repair"})
            write("native-Blade.json", {"city_action":[99,"return"],"city_at":114})
            self.assertEqual(plugin.GoldLog().gameplay_line(line,report,[],{}), {"kind":"return_to_town_plugin"})
            write("native-Blade.json", {"city_action":[100,"return"],"city_at":2})
            self.assertIsNone(plugin.coordinator_return(report))
            write("native-Blade.json", {"city_action":[100,"return"],"city_at":114})
            write("member-Blade.json", {"writer":os.getpid()+1,"name":"Blade","at":119})
            self.assertIsNone(plugin.coordinator_return(report))
            self.assertEqual(plugin.GoldLog().gameplay_line(b"[10:20:30] Returning to town due to other native reason",
                                                            report,[],{}), {"kind":"return_to_town_native"})

    def test_bot_activity_prefers_native_status_and_expires_owned_actions(self):
        plugin = self.plugin
        me = dict(player_id=12, botting=True, locale=22)
        a = plugin.BotActivity()
        with patch.object(plugin.phBot, "get_status", create=True, return_value="botting") as native:
            a.learn(me, [{"id":700, "skill_groups":["buff"]}])
            cast = struct.pack("<BHIIIIB", 1, 0, 700, 13, 9, 12, 0)
            a.cast(cast)
            self.assertEqual(a.read(me), "botting")
            a.cast(struct.pack("<BHIIIIB", 1, 0, 700, 12, 9, 12, 0))
            self.assertEqual(a.read(me), "botting (buffs)")
            a.observe("pick")
            self.assertEqual(a.read(me), "botting (pick)")
            native.return_value = "Botting (Attack)"
            self.assertEqual(a.read(me), "Botting (Attack)")
            native.return_value = "botting"
            with patch.object(plugin.time, "monotonic", return_value=time.monotonic()+10):
                self.assertEqual(a.read(me),"botting")
            a.observe("pick")
            self.assertEqual(a.read(dict(me,player_id=99)),"botting")

    def test_request_sends_native_fields_over_verified_https_without_redirects(self):
        report = self.plugin.collect(self.plugin.get_character_data())
        self.assertLess(abs(report["at"] - time.time()), 2)
        self.assertNotIn("account", report)
        self.assertEqual(report["game_account_id"], 17)
        opener = MagicMock()
        opener.open.return_value.__enter__.return_value.status = 204
        opener.open.return_value.__enter__.return_value.getheader.side_effect = {
            "X-Sroster-Native-Console": "1", "X-Sroster-Live-Stall-Sales": "1", "X-Sroster-Live-Cargo": "1",
            "X-Sroster-Inventory-Renewal": "1",
            "X-Sroster-Console-Navigation": "1",
            "X-Sroster-Console-Script-Teleport": "1",
            "X-Sroster-Live-Guild": "1", "X-Sroster-Live-Academy": "1",
            "X-Sroster-Live-Quests": "1", "X-Sroster-Live-Players": "1",
            "X-Sroster-Quest-Objectives": "1",
            "X-Sroster-Live-Town-Shops": "1",
            "X-Sroster-Live-Storage": "1",
            "X-Sroster-Live-Storage-Same-Second": "1",
            "X-Sroster-Live-Avatar": "1",
            "X-Sroster-Condition-Functions": "1",
            "X-Sroster-Condition-Job-Suit": "1",
            "X-Sroster-Condition-Item-Count": "1",
            "X-Sroster-Training-Script-Assignments": "1",
            "X-Sroster-Party-Regions": "1", "X-Sroster-Live-Level-Ups": "1", "X-Sroster-Live-Alchemy-Attempts": "1",
            "X-Sroster-Live-Combat": "1",
            "X-Sroster-Live-Combat-Archive": "1",
            "X-Sroster-Live-Combat-Hit-Metrics": "1",
            "X-Sroster-Live-Combat-Target": "1",
            "X-Sroster-Live-Direct-DPS": "1",
        }.get
        with patch.object(self.plugin.request, "build_opener", return_value=opener) as build:
            result = self.plugin.send(self.config, report)
            self.assertEqual(result, self.plugin.ReportCapabilities(console=True, stall_sales=True, cargo=True, inventory_renewal=True,
                                                                    guild=True, academy=True, quests=True, players=True,
                                                                    party_regions=True, level_ups=True, alchemy_attempts=True,
                                                                    town_shops=True, console_navigation=True, storage=True,
                                                                    storage_same_second=True, avatar=True,
                                                                    condition_functions=True, condition_job_suit=True,
                                                                    condition_item_count=True,
                                                                    training_script_assignments=True, quest_objectives=True,
                                                                    console_script_teleport=True, combat=True, combat_archive=True,
                                                                    combat_hit_metrics=True, combat_target=True, direct_dps=True))
        self.assertEqual(self.plugin.outcome, "sent")
        guard, https = build.call_args.args
        self.assertIsNone(guard.redirect_request(None, None, 302, "", {}, "https://other.example"))
        self.assertTrue(https._context.check_hostname)
        req = opener.open.call_args.args[0]
        self.assertEqual(req.full_url, self.config["endpoint"])
        self.assertEqual(req.get_header("Authorization"), "Bearer " + self.token)
        data = json.loads(req.data)
        expected = {"role": "Blade", "weapon": "Dao +7", "xp": 20, "max_xp": 100,
                    "party_size": 2, "masteries": {"Fire": 51}, "buffs": ["Shield"],
                    "potions": {"hp": 19, "mp": 0}, "free_slots": 2, "durability": 98,
                    "mobs": ["Wolf"], "bank_gold": 1000, "region": 12, "camp_region": -17, "camp_x":129.25,"camp_y":-5,"pick_radius":30, "job_level":5, "job_xp":110, "job_max_xp":200, "kill_count":32}
        for field, value in expected.items():
            self.assertEqual(data[field], value, field)
        self.assertEqual(data["inventory"][0]["slot"], 13)
        self.assertEqual(data["inventory"][0]["quantity"], 19)
        self.assertEqual(data["inventory"][0]["code"], "ITEM_ETC_HP_POTION_01")
        self.assertNotIn("private-fixture", req.data.decode())

    def test_full_report_uses_the_current_native_region_for_the_zone_and_teleport_counter(self):
        plugin = self.plugin
        plugin.gold_location_epoch = 3
        with patch.object(plugin.phBot, "get_position", create=True,
                          return_value={"region": 25000, "x": 25, "y": 36, "z": 1}):
            report = plugin.collect(plugin.get_character_data())
        plugin.phBot.get_zone_name.assert_called_once_with(25000)
        self.assertEqual((report["region"], report["zone"], report["location_epoch"]), (25000, "Zone", 3))

    def test_full_and_live_buff_reads_distinguish_empty_and_unavailable(self):
        plugin = self.plugin
        me = plugin.get_character_data()
        bag = plugin.get_inventory()
        publisher = plugin.LiveMeasurementPublisher()
        samples = [
            ({1: {"name": "Ward"}, 2: {"name": "Ward"},
              3: {"servername": "SKILL_FIXTURE_ONLY"}, 4: {"name": "Bénédiction", "servername": "NATIVE_CODE"}},
             ["Bénédiction", "SKILL_FIXTURE_ONLY", "Ward"]),
            ({}, []),
            (None, None),
            ({1: {"name": "Known"}, 2: {"name": ""}}, None),
        ]
        for native, expected in samples:
            with self.subTest(native=native), patch.object(plugin.phBot, "get_active_skills", return_value=native):
                self.assertEqual(plugin.collect(me)["buffs"], expected)
                self.assertEqual(publisher.read_details(me["name"], bag, None, plugin.VSRO)["buffs"], expected)
        with patch.object(plugin.phBot, "get_active_skills", side_effect=RuntimeError), \
                patch.object(plugin.phBot, "get_mastery", return_value=None):
            report = plugin.collect(me)
            self.assertIsNone(report["buffs"])
            self.assertNotIn("masteries", report)
        with patch.object(plugin.phBot, "get_mastery", return_value={4: {"name": "Untrained", "level": 0}}):
            self.assertEqual(plugin.collect(me)["masteries"], {})

    def test_publisher_reuses_one_secure_socket_and_falls_back_after_a_lost_acknowledgement(self):
        plugin = self.plugin
        config = dict(self.config, publisher_websocket=False)
        connection = MagicMock()
        connection.getstatus.return_value = 101
        connection.recv.side_effect = ['{"status":204}', '{"status":204}', OSError("connection closed")]
        transport = MagicMock(WebSocketException=RuntimeError)
        transport.create_connection.return_value = connection
        https = MagicMock()
        https.open.return_value.__enter__.return_value.status = 204
        bodies = [{"sequence": value} for value in range(1, 5)]
        with patch.object(plugin, "websocket", transport), patch.object(plugin, "publisher_client", return_value=https):
            plugin.post(config, bodies[0], "telemetry/live")
            plugin.post(config, bodies[1], "telemetry/console")
            https.open.assert_not_called()
            plugin.post(config, bodies[2], "telemetry/console")
            plugin.post(config, bodies[3], "telemetry/live")
        self.assertEqual(transport.create_connection.call_count, 1)
        call = transport.create_connection.call_args
        self.assertEqual(call.args, ("wss://local.example/v1/telemetry/socket",))
        self.assertEqual(call.kwargs["redirect_limit"], 0)
        self.assertTrue(call.kwargs["suppress_origin"])
        self.assertTrue(call.kwargs["sslopt"]["context"].check_hostname)
        self.assertEqual([json.loads(call.args[0]) for call in connection.send.call_args_list], [
            {"kind": kind, "payload": body} for kind, body in zip(("measurements", "console", "console"), bodies)
        ])
        self.assertEqual([json.loads(call.args[0].data) for call in https.open.call_args_list], bodies[2:])
        connection.shutdown.assert_called_once_with()

    def test_publisher_socket_preserves_the_selected_network_and_reports_application_rejections(self):
        plugin = self.plugin
        config = self.config
        source = plugin.network_source(7, "192.0.2.10")
        connection, tcp, tls = MagicMock(), MagicMock(), MagicMock()
        connection.getstatus.return_value = 101
        connection.recv.return_value = '{"status":409}'
        transport = MagicMock(WebSocketException=RuntimeError)
        transport.create_connection.return_value = connection
        with patch.object(plugin, "websocket", transport), patch.object(plugin, "read_network_source", return_value=source), \
             patch.object(plugin, "connect_from_source", return_value=tcp) as connect, \
             patch.object(plugin.ssl.SSLContext, "wrap_socket", return_value=tls) as wrap, \
             patch.object(plugin, "publisher_client") as https:
            with self.assertRaises(plugin.error.HTTPError) as failure:
                plugin.post(config, {"sequence": 1}, "telemetry/live")
            self.assertEqual(failure.exception.code, 409)
            https.assert_not_called()
        connect.assert_called_once_with(source, ("local.example", 443), 2)
        wrap.assert_called_once_with(tcp, server_hostname="local.example")
        self.assertIs(transport.create_connection.call_args.kwargs["socket"], tls)

    def test_durable_snapshots_use_https_and_events_share_the_negotiated_socket(self):
        plugin = self.plugin
        connection = MagicMock()
        connection.getstatus.return_value = 101
        connection.getheaders.return_value = {"x-sroster-socket-snapshots": "1"}
        connection.recv.return_value = '{"status":204}'
        transport = MagicMock(WebSocketException=RuntimeError)
        transport.create_connection.return_value = connection
        https = MagicMock()
        response = https.open.return_value.__enter__.return_value
        response.status = 204
        response.getheader.side_effect = {"X-Sroster-Native-Console": "1", "X-Sroster-Live-Combat": "1"}.get
        report = plugin.collect(plugin.get_character_data())
        target = {key: report[key] for key in ("server", "name", "at")}
        event = dict(target, events=[{"kind": "death"}])
        with patch.object(plugin, "websocket", transport), patch.object(plugin, "publisher_client", return_value=https):
            capabilities = plugin.post(self.config, report)
            self.assertTrue(capabilities.console)
            self.assertTrue(capabilities.combat)
            self.assertFalse(capabilities.guild)
            plugin.post(self.config, target, "training")
            transport.create_connection.assert_not_called()
            plugin.post(self.config, event, "events")
        self.assertEqual([json.loads(call.args[0].data) for call in https.open.call_args_list], [report, target])
        self.assertEqual(json.loads(connection.send.call_args.args[0]), {"kind": "snapshot", "route": "events", "payload": event})

    def test_event_batch_uses_https_if_the_receiver_lacks_generic_socket_envelopes(self):
        plugin = self.plugin
        connection = MagicMock()
        connection.getstatus.return_value = 101
        connection.getheaders.return_value = {}
        transport = MagicMock(WebSocketException=RuntimeError)
        transport.create_connection.return_value = connection
        https = MagicMock()
        https.open.return_value.__enter__.return_value.status = 204
        with patch.object(plugin, "websocket", transport), patch.object(plugin, "publisher_client", return_value=https):
            plugin.post(self.config, {"events": []}, "events")
        connection.send.assert_not_called()
        https.open.assert_called_once()

    def test_control_polls_reuse_system_trust_and_reload_a_custom_trust_store(self):
        plugin = self.plugin
        with patch.object(plugin.ssl, "create_default_context") as create:
            self.assertIs(plugin.publisher_tls_context(None), plugin.publisher_tls_context(None))
            create.assert_called_once_with()
            bundle = self.root / "receiver-ca.pem"
            plugin.publisher_tls_context(bundle)
            plugin.publisher_tls_context(bundle)
            self.assertEqual(create.call_count, 3)
            create.assert_called_with(cafile=str(bundle))

    def test_publisher_never_sends_a_frame_after_a_redirect_response(self):
        plugin = self.plugin
        config = self.config
        connection = MagicMock()
        connection.getstatus.return_value = 302
        transport = MagicMock(WebSocketException=RuntimeError)
        transport.create_connection.return_value = connection
        https = MagicMock()
        https.open.return_value.__enter__.return_value.status = 204
        with patch.object(plugin, "websocket", transport), patch.object(plugin, "publisher_client", return_value=https):
            plugin.post(config, {"sequence": 1}, "telemetry/live")
        connection.send.assert_not_called()
        connection.shutdown.assert_called_once_with()
        https.open.assert_called_once()

    def test_world3d_publisher_reads_live_claims_and_bounded_asset_jobs(self):
        opener = MagicMock()
        response = opener.open.return_value.__enter__.return_value
        response.status = 200
        jobs = [{"id": str(i), "build": "a" * 64, "kind": "mesh", "key": "a" * 176 + ".bms"}
                for i in range(16)]
        live_claim = {"claim": 1234}
        response.read.side_effect = [json.dumps(live_claim).encode(), json.dumps(jobs).encode(), b"x" * 8193]
        with patch.object(self.plugin, "publisher_client", return_value=opener):
            self.assertEqual(self.plugin.post(self.config, {"name": "Blade"}, "3d/live/next"), live_claim)
            self.assertEqual(self.plugin.post(self.config, {"name": "Blade"}, "3d/assets/next"), jobs)
            with self.assertRaisesRegex(ValueError, "Unexpected publisher response"):
                self.plugin.post(self.config, {"name": "Blade"}, "3d/assets/next")
        self.assertEqual([call.args[0] for call in response.read.call_args_list], [4097, 8193, 8193])

    def test_credential_only_enrollment_uses_the_public_endpoint_and_all_characters(self):
        plugin = self.plugin
        plugin.CONFIG.unlink()
        self.assertIsNone(plugin.read_config())
        (self.root / "Sroster.token").write_text(self.token)
        config = plugin.read_config()
        self.assertEqual(config, {
            "endpoint": "https://sroster.fahrican.com/v1/report", "token_file": "Sroster.token",
        })
        me = plugin.get_character_data()
        self.assertTrue(plugin.selected(config, me))
        self.assertTrue(plugin.command_enabled(config, me))
        native_calls = {name: MagicMock() for name in plugin.NATIVE_ACTIONS.values()}
        with patch.multiple(plugin.phBot, create=True, **native_calls):
            for action in plugin.NATIVE_ACTIONS:
                with self.subTest(action=action):
                    self.assertTrue(plugin.action_enabled(config, me, action))
        plugin.CONFIG.write_text(json.dumps({**self.config, "characters": []}))
        config = plugin.read_config()
        self.assertEqual(config["endpoint"], self.config["endpoint"])
        self.assertFalse(plugin.selected(config, me))

    def test_legion_supplies_share_native_carried_counts_and_keep_other_scrolls_separate(self):
        plugin = self.plugin
        me = dict(plugin.get_character_data(), locale=plugin.VSRO)
        bag = plugin.get_inventory()
        slots = bag["items"]
        slots.extend([None] * 8)
        bag["size"] = 23
        slots[8] = {"servername": "ITEM_ETC_SCROLL_RETURN_01", "quantity": 99}
        slots[14] = {"servername": "ITEM_ETC_ALL_POTION_05", "quantity": 8, "name": "Vigor (translated)"}
        slots[15] = {"model": 61, "quantity": 3}
        slots[16] = {"servername": "ITEM_ETC_SCROLL_RETURN_01", "quantity": 2}
        slots[17] = {"servername": "ITEM_MALL_REVERSE_RETURN_SCROLL", "quantity": 7}
        slots[18] = {"servername": "ITEM_ETC_SCROLL_RETURN_02", "quantity": 3, "name": "Return Scroll"}
        slots[19] = {"servername": "ITEM_ETC_ALL_SPOTION_01", "quantity": 4, "name": "Vigor Recovery Potion"}
        slots[20] = {"servername": "ITEM_ETC_E050314_MINT", "quantity": 11}
        slots[23] = {"servername": "ITEM_ETC_ALL_POTION_05", "quantity": 65}
        expected_potions = {"hp": 19, "mp": 0, "vigor": 8}
        publisher = plugin.LiveMeasurementPublisher()
        with patch.object(plugin.phBot, "get_item", create=True, return_value={
                "servername": "ITEM_ETC_SCROLL_RETURN_01", "tid1": 3, "tid2": 3, "tid3": 1}):
            full = plugin.collect(me)
            live = publisher.read_details(me["name"], bag, None, plugin.VSRO)
            for reading in (full, live):
                self.assertEqual(reading["potions"], expected_potions)
                self.assertEqual(reading["scrolls"], 5)
                self.assertEqual(reading["free_slots"], 2)
                self.assertEqual(reading["durability"], 98)
            empty = plugin.carried_supplies([None] * 22 + [{}], 23, plugin.VSRO)
            self.assertEqual(empty, {"free_slots": 10, "durability": None,
                                     "potions": {"hp": 0, "mp": 0, "vigor": 0}, "scrolls": 0})
            self.assertNotIn("scrolls", plugin.carried_supplies(slots, 23, 56))
            self.assertNotIn("vigor", plugin.carried_supplies(slots, 23, 56)["potions"])
            missing = publisher.read_details(me["name"], None, None, plugin.VSRO)
            for field in ("free_slots", "durability", "potions", "scrolls"):
                self.assertIsNone(missing[field])
            short_bag = {"items": slots[:15], "size": 23}
            truncated = publisher.read_details(me["name"], short_bag, None, plugin.VSRO)
            self.assertIsNone(truncated["free_slots"])
            self.assertIsNone(truncated["potions"])
            self.assertIsNone(truncated["scrolls"])
            self.assertEqual(truncated["durability"], 98)
            slots[6]["durability"] = 0
            slots[13]["quantity"] = "invalid"
            slots[14]["quantity"] = "invalid"
            partial = plugin.carried_supplies(slots, 23, plugin.VSRO)
            self.assertEqual(partial, {"free_slots": 2, "durability": 0, "potions": {"mp": 0}, "scrolls": 5})
            slots[21] = {"name": "Unidentified occupied slot"}
            unknown_item = plugin.carried_supplies(slots, 23, plugin.VSRO)
            self.assertEqual(unknown_item, {"free_slots": 1, "durability": 0, "potions": None, "scrolls": None})

    def test_live_measurements_publish_motion_and_vitals_between_heartbeats(self):
        plugin = self.plugin
        me = plugin.get_character_data()
        bag = plugin.get_inventory()
        scope = plugin.event_scope(self.config, "Legion", "Blade", me["account_id"])
        plugin.last_confirmed_game_frame = plugin.active_game_frame = (scope, 50)
        publisher = self.scripted_measurement_publisher()
        native = {"region": 25000, "x": 6428.25, "y": 1086.7, "z": 10}
        with patch.object(plugin.phBot, "get_position", create=True, return_value=native), \
             patch.object(publisher, "publish_inventory"), \
             patch.object(plugin.threading, "Thread") as thread:
            thread.return_value.is_alive.return_value = False
            publisher.tick(self.config, 1)
            upload = thread.call_args.kwargs["args"][1]
            self.assertEqual({key: value for key, value in upload.items()
                              if key not in ("values", "observed_at", "party_members", "nearby")}, {
                "server": "Legion", "name": "Blade", "at": 50,
                "game_session": plugin.game_session_id(plugin.game_epoch),
                "sequence": 1, "teleport": 0, "position": native, "party": [],
                "pets": {"rows": None}, "taxi": {"rows": None},
            })
            self.assertEqual(upload["values"]["hp"], 100)
            self.assertLess(abs(upload["observed_at"] - time.time()), 2)
            self.assertEqual(upload["values"]["job_type"], "Hunter")
            self.assertEqual(upload["values"]["job_name"], "Fixture")
            self.assertEqual(upload["values"]["xp"], 20)
            self.assertEqual(upload["values"]["zone"], "Zone")
            plugin.get_zone_name.assert_any_call(25000)
            self.assertEqual(upload["values"]["potions"], {"hp": 19, "mp": 0})
            self.assertEqual(upload["values"]["buffs"], ["Shield"])
            self.assertEqual(upload["values"]["weapon"], "Dao +7")
            self.assertIsNone(upload["values"]["shield"])
            self.assertNotIn("account", upload["values"])
            publisher.tick(self.config, 1.5)
            thread.assert_called_once()
            native["x"] += 2
            bag["items"][6] = {}
            bag["items"][7] = {"name": "Native arrows", "quantity": 88, "plus": 0}
            publisher.tick(self.config, 2)
            self.assertEqual(thread.call_args.kwargs["args"][1]["position"]["x"], native["x"])
            self.assertEqual(thread.call_args.kwargs["args"][1]["at"], 50)
            self.assertIsNone(thread.call_args.kwargs["args"][1]["values"]["weapon"])
            self.assertEqual(thread.call_args.kwargs["args"][1]["values"]["shield"], "Native arrows")
            thread.return_value.is_alive.return_value = True
            native["y"] += 2
            publisher.tick(self.config, 2.5)
            self.assertEqual(thread.call_count, 2)
            thread.return_value.is_alive.return_value = False
            bag["size"] += 1
            publisher.tick(self.config, 3)
            self.assertEqual(thread.call_args.kwargs["args"][1]["position"]["y"], native["y"])
            self.assertNotIn("weapon", thread.call_args.kwargs["args"][1]["values"])
            self.assertNotIn("shield", thread.call_args.kwargs["args"][1]["values"])
            bag["size"] -= 1
            publisher.tick({**self.config, "live_measurement_characters": []}, 7)
            self.assertEqual(thread.call_count, 3)
            publisher.tick(self.config, 7)
            self.assertEqual(thread.call_count, 4)
            plugin.gold_location_epoch += 1
            publisher.tick(self.config, 7.5)
            self.assertEqual(thread.call_args.kwargs["args"][1]["teleport"], 1)
            me["hp"] = 0
            me["current_exp"] = 24
            me["botting"] = False
            me["exp_ratio"] = 0
            me["gold_per_loop"] = 0
            me["sp_hour"] = 50
            me["job_level"] = 2
            me["job_name"] = "Renamed fixture"
            me["job_current_exp"] = 0
            me["job_max_exp"] = 100
            publisher.tick(self.config, 8)
            self.assertEqual(thread.call_args.kwargs["args"][1]["values"]["hp"], 0)
            self.assertEqual(thread.call_args.kwargs["args"][1]["values"]["xp"], 24)
            self.assertIs(thread.call_args.kwargs["args"][1]["values"]["botting"], False)
            latest = thread.call_args.kwargs["args"][1]["values"]
            self.assertEqual(latest["native_sp"], {"per_hour": 50})
            self.assertEqual(latest["exp_ratio"], 0)
            self.assertEqual(latest["gold_per_loop"], 0)
            self.assertEqual(latest["job_level"], 2)
            self.assertEqual(latest["job_name"], "Renamed fixture")
            self.assertEqual(latest["job_xp"], 0)
            self.assertEqual(latest["job_max_xp"], 100)
            del me["exp_ratio"], me["gold_per_loop"], me["sp_hour"]
            del me["max_exp"], me["job_level"], me["job_current_exp"], me["job_max_exp"]
            me["job_type"] = ""
            me["job_name"] = ""
            publisher.tick(self.config, 8.25)
            latest = thread.call_args.kwargs["args"][1]["values"]
            self.assertEqual(latest["xp"], 24)
            for field in ("native_sp", "exp_ratio", "gold_per_loop", "max_xp", "job_type", "job_level", "job_name",
                          "job_xp", "job_max_xp"):
                self.assertIsNone(latest[field])
            current_calls = thread.call_count
            plugin.active_game_frame = (scope, 51)
            publisher.tick(self.config, 8.5)
            self.assertEqual(thread.call_count, current_calls)
            plugin.last_confirmed_game_frame = (scope, 51)
            publisher.tick(self.config, 9)
            self.assertEqual(thread.call_count, current_calls + 1)
            self.assertEqual(thread.call_args.kwargs["args"][1]["at"], 51)
            native["region"] = 25001
            plugin.get_zone_name.return_value = "New zone"
            publisher.tick(self.config, 9.25)
            update = thread.call_args.kwargs["args"][1]
            self.assertEqual(update["position"]["region"], 25001)
            self.assertEqual(update["values"]["zone"], "New zone")
            plugin.get_zone_name.assert_any_call(25001)

    def test_live_party_positions_use_spawned_native_members_and_clear_the_last_marker(self):
        plugin = self.plugin
        me = plugin.get_character_data()
        scope = plugin.event_scope(self.config, "Legion", "Blade", me["account_id"])
        plugin.last_confirmed_game_frame = plugin.active_game_frame = (scope, 50)
        publisher = self.scripted_measurement_publisher()
        observer = {"region": 25000, "x": 6527.9, "y": 1095, "z": 10}
        scout = {"name": "Scout", "player_id": 22, "x": 6528, "y": 1095, "hp_percent": 10, "mp_percent": 8}
        members = {
            1: {"name": "Blade", "player_id": 11, "x": 6527.9, "y": 1095},
            2: scout,
            3: {"name": "Unspawned", "player_id": 0, "x": 6529, "y": 1095, "hp_percent": 0, "mp_percent": 9},
            4: {"name": "Unplaced", "player_id": 44, "region": 0, "x": 6530, "y": 1095},
        }
        plugin.get_party.return_value = members
        with patch.object(plugin.phBot, "get_position", create=True, return_value=observer), \
             patch.object(publisher, "publish_inventory"), \
             patch.object(plugin.threading, "Thread") as thread:
            thread.return_value.is_alive.return_value = False
            publisher.tick(self.config, 1)
            body = thread.call_args.kwargs["args"][1]
            self.assertEqual(body["party"], [{"name": "Scout", "region": 25001, "x": 6528, "y": 1095}])
            self.assertEqual(body["values"]["party_size"], 4)
            roster = {row["name"]: row for row in body["party_members"]}
            self.assertEqual(roster["Scout"]["hp"], 10)
            self.assertEqual(roster["Scout"]["mp"], 8)
            self.assertEqual(roster["Scout"]["position"]["region"], 25001)
            self.assertEqual(roster["Unspawned"]["hp"], 0)
            self.assertEqual(roster["Unspawned"]["mp"], 9)
            self.assertIsNone(roster["Unspawned"]["position"])
            self.assertNotIn("player_id", roster["Scout"])
            scout["x"] += 2
            publisher.tick(self.config, 1.5)
            thread.assert_called_once()
            publisher.tick(self.config, 2)
            self.assertEqual(thread.call_args.kwargs["args"][1]["party"][0]["x"], 6530)
            scout["hp_percent"] = 4
            publisher.tick(self.config, 3)
            self.assertEqual(thread.call_count, 3)
            updated = thread.call_args.kwargs["args"][1]
            self.assertEqual(updated["party_members"][1]["hp"], 4)
            self.assertEqual(updated["at"], 50)
            scout["player_id"] = 0
            publisher.tick(self.config, 4)
            self.assertEqual(thread.call_args.kwargs["args"][1]["party"], [])
            plugin.get_party.return_value = {}
            publisher.tick(self.config, 5)
            self.assertEqual(thread.call_args.kwargs["args"][1]["party_members"], [])
            plugin.get_party.return_value = None
            publisher.tick(self.config, 6)
            self.assertNotIn("party", thread.call_args.kwargs["args"][1])
            self.assertNotIn("party_members", thread.call_args.kwargs["args"][1])
            plugin.get_party.return_value = {**members, 5: {"hp_percent": 3}}
            publisher.tick(self.config, 7)
            self.assertNotIn("party_members", thread.call_args.kwargs["args"][1])

    def test_unspawned_party_regions_follow_native_membership_and_receiver_capability(self):
        plugin = self.plugin
        me = dict(plugin.get_character_data(), locale=plugin.VSRO, region=25000, x=6520, y=1090)
        plugin.get_character_data.return_value = me
        scope = plugin.event_scope(self.config, "Legion", "Blade", me["account_id"])
        plugin.last_confirmed_game_frame = plugin.active_game_frame = (scope, 50)
        native = {71: {"name": "Blade", "player_id": 11, "x": 6520, "y": 1090},
                  75: {"name": "Scout", "player_id": 0, "x": 0, "y": 0}}
        plugin.get_party.return_value = native
        plugin.get_zone_name.side_effect = {25000: "Native field", 25001: "Native road", -32767: "Native cave"}.get

        def position(region):
            return struct.pack("<H", region) + bytes(16 if region & 0x8000 else 10)

        def member(member_id, name, region):
            label = name.encode("ascii")
            return (struct.pack("<BIH", 0xFF, member_id, len(label)) + label
                    + struct.pack("<IBB", 1907, 81, 0x9A) + position(region) + bytes(11))

        def update(region):
            return struct.pack("<BIB", 6, 75, 0x20) + position(region)

        def scout(session=(scope, plugin.game_epoch)):
            return next(row for row in plugin.party_roster(native, me, session) if row["name"] == "Scout")

        matched = struct.pack("<BIIBB", 0xFF, 300, 71, 7, 2) + member(71, "Blade", 25000) + member(75, "Scout", 25001)
        plugin.handle_joymax(plugin.PARTY_MATCHED, matched)
        self.assertEqual(scout()["zone"], "Native road")
        self.assertEqual(scout()["remote_region"], 25001)
        self.assertIs(scout()["leader"], False)
        self.assertIsNone(scout()["position"])
        self.assertNotIn("distance", scout())
        self.assertNotIn("remote_region", scout((scope, plugin.game_epoch + 1)))
        self.assertIsNone(scout((scope, plugin.game_epoch + 1))["leader"])
        native[71]["leader"] = True  # The qualified packet supplies the current role even if a legacy flag disagrees.
        plugin.handle_joymax(plugin.PARTY_UPDATED, struct.pack("<BI", 9, 75))
        self.assertIs(scout()["leader"], True)
        self.assertIs(next(row for row in plugin.party_roster(native, me, (scope, plugin.game_epoch))
                           if row["name"] == "Blade")["leader"], False)
        member_list = struct.pack("<BIB", 0x02, 300, 2) + member(71, "Blade", 25000) + member(75, "Scout", 25001)
        plugin.handle_joymax(plugin.PARTY_MATCHED, member_list)
        self.assertIs(scout()["leader"], True)
        native[75] = dict(native[75], player_id=25, x=6526, y=1098)
        self.assertNotIn("remote_region", scout())
        self.assertEqual(scout()["distance"], 10.0)
        native[75] = dict(native[75], player_id=0, x=0, y=0)

        publisher = self.scripted_measurement_publisher()
        with patch.object(publisher, "publish_inventory"), patch.object(plugin.threading, "Thread") as thread:
            thread.return_value.is_alive.return_value = False
            publisher.tick(self.config, 1)
            draft = thread.call_args.kwargs["args"][1]
            self.assertNotIn("remote_region", draft["party_members"][1])
            publisher.party_region_frame = plugin.last_confirmed_game_frame
            plugin.handle_joymax(plugin.PARTY_UPDATED, update(32769))
            publisher.tick(self.config, 2)
            draft = thread.call_args.kwargs["args"][1]
            self.assertEqual(draft["party_members"][1]["remote_region"], 32769)
            self.assertEqual(draft["party_members"][1]["zone"], "Native cave")
            self.assertEqual((draft["party_members"][1]["hp"], draft["party_members"][1]["mp"]), (10, 9))
            self.assertIs(draft["party_members"][1]["leader"], True)
            self.assertEqual(draft["party"], [])

        native[75]["name"] = "Another member"
        changed_roster = plugin.party_roster(native, me, (scope, plugin.game_epoch))
        self.assertTrue(all("remote_region" not in row for row in changed_roster))
        renamed = next(row for row in changed_roster if row["name"] == "Another member")
        self.assertIsNone(renamed["leader"])
        native[75]["name"] = "Scout"
        plugin.handle_joymax(plugin.PARTY_UPDATED, struct.pack("<BIB", 3, 75, 4))
        self.assertNotIn("remote_region", scout())
        self.assertIsNone(scout()["leader"])
        plugin.handle_joymax(plugin.PARTY_UPDATED, update(32769))
        self.assertEqual(scout()["remote_region"], 32769)
        plugin.handle_joymax(plugin.PARTY_UPDATED, update(0))
        self.assertNotIn("remote_region", scout())
        plugin.handle_joymax(plugin.PARTY_UPDATED, b"\x02" + member(75, "Scout", 25002))
        self.assertEqual(scout()["remote_region"], 25002)
        self.assertNotIn("zone", scout())
        plugin.handle_joymax(plugin.PARTY_UPDATED, b"\x01\x0b\x00")
        self.assertNotIn("remote_region", scout())
        plugin.handle_joymax(plugin.PARTY_MATCHED, matched[:-1])
        self.assertNotIn("remote_region", scout())
        plugin.handle_joymax(plugin.PARTY_MATCHED, matched)
        plugin.handle_joymax(plugin.PARTY_CREATED, b"")
        self.assertNotIn("remote_region", scout())
        plugin.handle_joymax(plugin.PARTY_MATCHED, matched)
        plugin.joined_game()
        self.assertIsNone(plugin.party_observation.record)

    def test_native_combat_layout_keeps_hit_kinds_and_damage_slots_separate(self):
        plugin = self.plugin
        header = struct.pack("<BHIIIIB", 1, 0x3002, 714, 42, 11, 82, 1)
        knockdown = struct.pack("<BIIHiii", 0x84, (125 << 8) | 2, 16, 25000, 10, 0, 20)
        wall_hit = struct.pack("<BIHH", 7, (600 << 8) | 1, 4, 10)
        payload = b"\x02\x02" + struct.pack("<I", 82) + knockdown + b"\x02" + struct.pack("<I", 83) + wall_hit + b"\x08"
        cast = plugin.read_combat_cast(plugin.COMBAT_CAST_START, header + payload)
        self.assertEqual(cast.id, 11)
        self.assertFalse(cast.cancelled)
        self.assertEqual(cast.hits, [
            plugin.CombatHit(82, 4, 125, True, True), plugin.CombatHit(82, 2, 0, False),
            plugin.CombatHit(83, 7, 600, False), plugin.CombatHit(83, 8, 0, False),
        ])
        self.assertIsNone(plugin.read_combat_cast(plugin.COMBAT_CAST_START, header + payload[:-1]))
        self.assertIsNone(plugin.read_combat_cast(plugin.COMBAT_CAST_START, header + payload + b"\x00"))
        self.assertIsNone(plugin.read_combat_cast(plugin.COMBAT_CAST_START, header + payload[:-1] + b"\x09"))
        moved = header[:-1] + b"\x03" + payload + struct.pack("<Hiii", 25001, 100, 20, 30)
        self.assertEqual(plugin.read_combat_cast(plugin.COMBAT_CAST_START, moved), cast)
        cancelled = plugin.read_combat_cast(plugin.COMBAT_CAST_RESOLVE, struct.pack("<BHI", 2, 64, 11))
        self.assertEqual(cancelled, plugin.CombatCast(11, None, True))

    def test_death_recap_matches_incoming_hits_to_the_actor_and_login(self):
        plugin = self.plugin
        capture = plugin.DeathRecapCapture()
        me = dict(plugin.get_character_data(), player_id=42, hp=100, hp_max=100, dead=False)
        scope = plugin.event_scope(self.config, me["server"], me["name"], me["account_id"])
        context = (scope, 9, 1)
        capture.observe(context, me, 2)
        plugin.get_monsters.return_value = {
            70: {"name": "Wolf", "model": 1933, "type": 0},
            71: {"name": "Wolf", "model": 1934, "type": 1},
        }
        plugin.phBot.get_active_skills.return_value = {5: {"name": "Shield"}, 4: {"name": "Shield"}}

        def start(cast, caster, flags):
            return struct.pack("<BHIIIIB", 1, 0x3002, 714, caster, cast, 82, flags)

        def result(target, damage, fatal=False):
            return bytes((1, 1)) + struct.pack("<IBII", target, 0x80 if fatal else 0, damage << 8, 0)

        def immediate(cast, caster, target, damage, now):
            capture.capture(context, plugin.COMBAT_CAST_START, start(cast, caster, 1) + result(target, damage), now)

        def delayed(cast, target, damage, now):
            packet = struct.pack("<BIIB", 1, cast, target, 1) + result(target, damage, True)
            capture.capture(context, plugin.COMBAT_CAST_RESOLVE, packet, now)

        with patch.object(plugin.phBot, "get_skill", return_value={"name": "Bite"}, create=True):
            immediate(1, 70, 42, 5, 3)
            immediate(2, 70, 42, 22, 10)
            immediate(2, 70, 42, 22, 11)
            immediate(3, 42, 42, 50, 12)
            immediate(4, 71, 82, 50, 12)
            capture.capture(context, plugin.COMBAT_CAST_START, start(5, 71, 0), 31)
            capture.capture(context, plugin.COMBAT_CAST_START, start(6, 71, 0), 32)
            capture.capture(context, plugin.COMBAT_CAST_RESOLVE, struct.pack("<BHI", 2, 64, 6), 33)
            plugin.get_monsters.return_value = {}
            delayed(5, 42, 78, 34)
            delayed(6, 42, 90, 34)
            capture.observe(context, dict(me, hp=78), 34.5)
            recap = capture.finish(context, dict(me, hp=0, dead=True), 35)["death_recap"]

        self.assertEqual(recap["session"], plugin.game_session_id(9))
        rows = recap["context"]["hits"]
        self.assertEqual([(row["before_ms"], row["damage"], row["fatal"]) for row in rows],
                         [(25000, 22, False), (1000, 78, True)])
        self.assertEqual([row["attacker"]["model"] for row in rows], [1933, 1934])
        self.assertEqual([row["skill_name"] for row in rows], ["Bite", "Bite"])
        self.assertEqual(recap["context"]["hp"], [
            {"before_ms": 500, "hp": 78, "max": 100}, {"before_ms": 0, "hp": 0, "max": 100}])
        self.assertEqual(recap["context"]["buffs"], [{"id": 4, "name": "Shield"}, {"id": 5, "name": "Shield"}])
        self.assertIsNone(capture.finish(context, me, 36))

        new_context = (scope, 10, 1)
        capture.observe(new_context, me, 38)
        delayed(5, 42, 78, 39)
        plugin.phBot.get_active_skills.return_value = None
        recap = capture.finish(new_context, dict(me, hp=0, dead=True), 40)["death_recap"]
        self.assertEqual(recap["context"]["hits"], [])
        self.assertIsNone(recap["context"]["buffs"])

    def test_death_recap_uses_exact_potion_broadcasts_and_tracks_coverage(self):
        plugin = self.plugin
        capture = plugin.death_recap
        me = dict(plugin.get_character_data(), locale=plugin.VSRO, player_id=42, hp_max=100, dead=False)
        scope = plugin.event_scope(self.config, me["server"], me["name"], me["account_id"])
        context = (scope, plugin.game_epoch, plugin.gold_location_epoch)
        plugin.active_game_frame = (scope, int(time.time()))
        plugin.game_loading = False
        native = {
            644: {"tid1": 3, "tid2": 1, "tid3": 1, "name": "Can İksiri (Büyük)", "servername": "ITEM_ETC_HP_POTION_05"},
            771: {"tid1": 3, "tid2": 1, "tid3": 3, "servername": "ITEM_ETC_ALL_POTION_02"},
            772: {"tid1": 3, "tid2": 1, "tid3": 3, "name": "Trial item", "servername": "ITEM_EVENT_TRIAL_REWARD"},
            992: {"tid1": 3, "tid2": 1, "tid3": 4, "name": "Pet potion", "servername": "ITEM_ETC_COS_HP_POTION_01"},
        }

        def packet(actor, model, tick):
            with patch.object(plugin.time, "monotonic", return_value=tick):
                plugin.handle_joymax(plugin.ITEM_USE_EFFECT, struct.pack("<II", actor, model))

        with patch.object(plugin.phBot, "get_item", side_effect=native.get, create=True) as get_item:
            capture.observe(context, me, 0)
            packet(42, 644, 2)
            packet(41, 644, 10)
            packet(42, 992, 20)
            packet(42, 644, 24)
            packet(42, 771, 34.5)
            packet(42, 772, 35)
            finished = capture.finish(context, dict(me, hp=0, dead=True), 36)
            observation = finished["death_recap_potions"]
            self.assertEqual(observation, {"covered": False, "uses": [
                {"before_ms": 12000, "model": 644, "kind": "hp", "name": "Can İksiri (Büyük)"},
                {"before_ms": 1500, "model": 771, "kind": "vigor", "name": None},
            ]})
            self.assertNotIn("potions", finished["death_recap"]["context"])
            self.assertEqual(get_item.call_count, 4)

            capture.observe(context, me, 40)
            packet(42, 992, 54)
            self.assertEqual(capture.finish(context, me, 71)["death_recap_potions"], {"covered": True, "uses": []})
            capture.observe(context, me, 72)
            packet(42, 644, 85)
            plugin.gold_location_epoch += 1
            moved = (scope, plugin.game_epoch, plugin.gold_location_epoch)
            capture.observe(moved, me, 86)
            self.assertEqual(capture.finish(moved, me, 87)["death_recap_potions"], {"covered": False, "uses": []})

    def test_death_recap_uses_fresh_native_spawns_before_phbot_lists_the_attacker(self):
        plugin = self.plugin
        capture = plugin.death_recap
        me = dict(plugin.get_character_data(), locale=plugin.VSRO, player_id=42, hp_max=100, dead=False)
        plugin.get_character_data.return_value = me
        plugin.get_monsters.return_value = {}
        scope = plugin.event_scope(self.config, me["server"], me["name"], me["account_id"])
        context = (scope, plugin.game_epoch, plugin.gold_location_epoch)
        plugin.active_game_frame = (scope, int(time.time()))
        plugin.game_loading = False
        capture.observe(context, me, 10)

        model = 9002
        uid = 203
        code = "MOB_FIELD_FIXTURE"
        name = "Yeni Gelen Kurt"
        spawn = (struct.pack("<IIHfffH", model, uid, 25000, 100, 0, 180, 0)
                 + struct.pack("<BBBHIfffB", 0, 1, 0, 0, 1, 40, 60, 100, 0)
                 + b"\x00\x08\x00")
        layouts = ({}, {model: (code, (2, 1, 1))}, set())
        with patch.object(plugin, "read_spawn_layouts", return_value=layouts), \
             patch.object(plugin.phBot, "get_monster", return_value={"servername": code, "name": name}, create=True):
            plugin.handle_joymax(plugin.ENTITY_SPAWN, spawn[:-1])
            self.assertIsNone(capture.attacker(uid))
            plugin.handle_joymax(plugin.ENTITY_SPAWN, spawn)
            self.assertEqual(capture.attacker(uid), {"kind": "monster", "name": name, "model": model, "native_rank": None})

            plugin.get_monsters.return_value = {uid: {"model": 9003, "name": "Ambiguous name", "type": 8}}
            self.assertIsNone(capture.attacker(uid))
            plugin.get_monsters.return_value = {uid: {"model": model, "name": name, "type": 17}}
            self.assertEqual(capture.attacker(uid)["native_rank"], 17)
            plugin.get_monsters.return_value = {}

            hit = (struct.pack("<BHIIIIB", 1, 0x3002, 714, uid, 7, 42, 1)
                   + b"\x01\x01" + struct.pack("<IBII", 42, 0x80, 100 << 8, 0))
            with patch.object(plugin.time, "monotonic", return_value=12):
                plugin.handle_joymax(plugin.COMBAT_CAST_START, hit)
            plugin.handle_joymax(plugin.ENTITY_DESPAWN, struct.pack("<I", uid))
            self.assertIsNone(capture.attacker(uid))
            recap = capture.finish(context, dict(me, hp=0, dead=True), 13)["death_recap"]["context"]
            self.assertEqual(recap["hits"][0]["attacker"]["name"], name)

            nearby = plugin.nearby_spawns
            nearby.remember(44, plugin.SpawnPlayer("Scout", None, [], None, 1, True), plugin.UNKNOWN_SPAWN_MOTION)
            self.assertEqual(nearby.recap_actor(context, 44)["kind"], "player")
            self.assertIsNone(nearby.recap_actor((scope, context[1] + 1, context[2]), 44))

    def test_death_recap_qualifies_fatal_player_state_at_hit_on_the_same_spawn(self):
        plugin = self.plugin
        capture = plugin.death_recap
        me = dict(plugin.get_character_data(), locale=plugin.VSRO, player_id=42, hp_max=100, dead=False)
        plugin.get_character_data.return_value = me
        plugin.get_monsters.return_value = {}
        scope = plugin.event_scope(self.config, me["server"], me["name"], me["account_id"])
        context = (scope, plugin.game_epoch, plugin.gold_location_epoch)
        plugin.active_game_frame = (scope, int(time.time()))
        plugin.game_loading = False
        actor = 44
        motion = (struct.pack("<IHfffH", actor, 25000, 100, 0, 180, 0)
                  + struct.pack("<BBBHIfffB", 0, 1, 0, 0, 1, 40, 60, 100, 0))

        def feed(opcode, packet, now):
            with patch.object(plugin.time, "monotonic", return_value=now):
                plugin.handle_joymax(opcode, packet)

        def spawn(state, now):
            packet = (struct.pack("<I", 960001) + bytes((0, 0, 0, 0, 90, 0, 5, 0, 0))
                      + motion + b"\x05\x00Rival" + bytes((0, 0, state, 0, 0))
                      + bytes(3 + 2 + 4 + 2 + 14 + 2 + 1))
            feed(plugin.ENTITY_SPAWN, packet, now)

        def attack(cast, now, *, delayed=False):
            packet = struct.pack("<BHIIIIB", 1, 0x3002, 714, actor, cast, 42, 0 if delayed else 1)
            feed(plugin.COMBAT_CAST_START, packet if delayed else packet + hit, now)

        def resolve(cast, now):
            feed(plugin.COMBAT_CAST_RESOLVE, struct.pack("<BIIB", 1, cast, 42, 1) + hit, now)

        hit = b"\x01\x01" + struct.pack("<IBII", 42, 0x80, 100 << 8, 0)
        with patch.object(plugin.phBot, "get_monster", return_value={"servername": "CHAR_CH_WOMAN_FIXTURE"}, create=True):
            capture.observe(context, me, 10)
            spawn(1, 11)
            attack(1, 12, delayed=True)
            feed(plugin.ENTITY_STATE, struct.pack("<IBB", actor, 7, 2), 13)
            resolve(1, 14)
            first = capture.finish(context, dict(me, hp=0, dead=True), 15)
            self.assertEqual(first["death_recap_fatal_pvp"], 2)
            self.assertEqual(first["death_recap"]["context"]["hits"][0]["attacker"]["name"], "Rival")
            self.assertNotIn("pvp_state", first["death_recap"]["context"]["hits"][0])

            capture.observe(context, me, 20)
            attack(2, 21, delayed=True)
            feed(plugin.ENTITY_DESPAWN, struct.pack("<I", actor), 22)
            spawn(2, 23)
            resolve(2, 24)
            self.assertNotIn("death_recap_fatal_pvp", capture.finish(context, me, 25))

            capture.observe(context, me, 30)
            feed(plugin.ENTITY_STATE, struct.pack("<IBB", actor, 7, 1), 31)
            attack(3, 32)
            self.assertEqual(capture.finish(context, me, 33)["death_recap_fatal_pvp"], 1)

    def test_native_combat_evidence_only_counts_own_correlated_hits_in_the_opt_in_window(self):
        plugin = self.plugin
        evidence = plugin.combat_evidence
        me = dict(plugin.get_character_data(), locale=plugin.VSRO, player_id=42)
        plugin.get_character_data.return_value = me
        scope = plugin.event_scope(self.config, me["server"], me["name"], me["account_id"])
        plugin.joined_game()
        plugin.active_game_frame = (scope, 50)
        config = {**self.config, "combat_evidence_characters": self.config["characters"]}
        hit = struct.pack("<BBIBII", 1, 1, 82, 0, (250 << 8) | 1, 0)

        def start(cast, caster=42, hit_data=b""):
            return struct.pack("<BHIIIIB", 1, 0x3002, 714, caster, cast, 82, bool(hit_data)) + hit_data

        def resolve(cast, hit_data=hit):
            return struct.pack("<BIIB", 1, cast, 82, 1) + hit_data

        def receive(opcode, data):
            self.assertTrue(plugin.handle_joymax(opcode, data))

        evidence.tick(self.config, plugin.active_game_frame, 10)
        self.assertIsNone(evidence.actor)
        evidence.tick(config, plugin.active_game_frame, 10)
        self.assertEqual(evidence.actor, 42)
        with patch.object(plugin.time, "monotonic", return_value=12):
            receive(plugin.COMBAT_CAST_START, start(1, caster=98, hit_data=hit))
            receive(plugin.COMBAT_CAST_RESOLVE, resolve(1))
            receive(plugin.COMBAT_CAST_START, start(2, hit_data=hit))
            receive(plugin.COMBAT_CAST_START, start(2, hit_data=hit))
            receive(plugin.COMBAT_CAST_RESOLVE, resolve(2))
            receive(plugin.COMBAT_CAST_START, start(3))
            receive(plugin.COMBAT_CAST_RESOLVE, resolve(3))
            receive(plugin.COMBAT_CAST_RESOLVE, resolve(3))
            receive(plugin.COMBAT_CAST_START, start(4))
            receive(plugin.COMBAT_CAST_RESOLVE, struct.pack("<BHI", 2, 64, 4))
            receive(plugin.COMBAT_CAST_RESOLVE, resolve(4))
            receive(plugin.COMBAT_CAST_START, start(5))
            plugin.teleported()
            receive(plugin.COMBAT_CAST_RESOLVE, resolve(5))
            receive(plugin.COMBAT_CAST_START, start(6, hit_data=hit[:-1]))
        result = dict(instant=1, delayed=1, hits=2, damage=500, unsupported=1, truncated=False)
        self.assertEqual(evidence.counts, result)
        with patch.object(plugin.time, "monotonic", return_value=70):
            receive(plugin.COMBAT_CAST_START, start(7, hit_data=hit))
            evidence.tick(config, plugin.active_game_frame, 70)
            evidence.tick(config, plugin.active_game_frame, 71)
        sample = [line[0][0] for line in plugin.log.call_args_list if json.dumps(result) in line[0][0]]
        self.assertEqual(len(sample), 1)
        self.assertNotIn(me["name"], sample[0])
        self.assertNotIn(self.token, sample[0])

        evidence.tick(config, None, 72)
        evidence.tick(config, plugin.active_game_frame, 73)
        self.assertEqual(evidence.actor, 42)
        changed = {**config, "combat_evidence_characters": [{"server": "Legion", "name": "Another"}]}
        evidence.tick(changed, plugin.active_game_frame, 74)
        self.assertIsNone(evidence.actor)

    def test_native_combat_sample_groups_known_monster_instances_and_separates_reused_ids(self):
        plugin = self.plugin
        evidence = plugin.combat_evidence
        me = dict(plugin.get_character_data(), locale=plugin.VSRO, player_id=42)
        plugin.get_character_data.return_value = me
        scope = plugin.event_scope(self.config, me["server"], me["name"], me["account_id"])
        plugin.joined_game()
        plugin.active_game_frame = (scope, 50)
        config = {**self.config, "combat_evidence_characters": self.config["characters"]}
        monsters = {uid: {"model": 1933, "name": "Fixture monster"} for uid in [82, 83, 84]}
        plugin.get_monsters.return_value = monsters
        evidence.tick(config, plugin.active_game_frame, 10)

        def hits(targets):
            width = max(len(rows) for rows in targets.values())
            result = bytearray([width, len(targets)])
            for uid, rows in targets.items():
                result.extend(struct.pack("<I", uid))
                for amount, fatal in rows:
                    result.extend(struct.pack("<BII", 0x80 if fatal else 0, (amount << 8) | 1, 0))
                result.extend(b"\x02" * (width - len(rows)))
            return bytes(result)

        def start(cast, targets=None):
            payload = struct.pack("<BHIIIIB", 1, 0x3002, 714, 42, cast, 82, int(targets is not None))
            plugin.handle_joymax(plugin.COMBAT_CAST_START, payload + (hits(targets) if targets is not None else b""))

        with patch.object(plugin.time, "monotonic", return_value=11) as clock:
            start(1, {82: [(50, False), (10, False)], 83: [(20, False)], 90: [(10, False)]})
            clock.return_value = 12
            start(2)
            plugin.handle_joymax(plugin.COMBAT_CAST_RESOLVE,
                                 struct.pack("<BIIB", 1, 2, 82, 1) + hits({82: [(15, True)], 83: [(5, False)]}))
            self.assertEqual(evidence.encounters, [
                {"model": 1933, "first_hit_ms": 1000, "last_hit_ms": 2000, "end_ms": 2000,
                 "hits": 3, "damage": 75, "outcome": "fatal_hit"},
                {"model": 1933, "first_hit_ms": 1000, "last_hit_ms": 2000, "end_ms": None,
                 "hits": 2, "damage": 25, "outcome": None},
            ])
            clock.return_value = 13
            plugin.handle_joymax(plugin.ENTITY_GROUP_BEGIN, b"\x02\x02\x00")
            plugin.handle_joymax(plugin.ENTITY_GROUP_DATA, struct.pack("<I", 82))
            plugin.handle_joymax(plugin.ENTITY_GROUP_END, b"")
            start(3, {82: [(5, False)]})
            self.assertEqual(len(evidence.encounters), 2)
            self.assertEqual(evidence.unmatched_hits, 2)

            clock.return_value = 14
            plugin.handle_joymax(plugin.ENTITY_GROUP_BEGIN, b"\x02\x01\x00")
            uid = struct.pack("<I", 82)
            plugin.handle_joymax(plugin.ENTITY_GROUP_DATA, uid[:1])
            plugin.handle_joymax(plugin.ENTITY_GROUP_DATA, uid[1:])
            plugin.handle_joymax(plugin.ENTITY_GROUP_END, b"")
            start(4, {82: [(30, False)]})
            self.assertEqual(evidence.encounters[2]["first_hit_ms"], 4000)
            self.assertEqual(evidence.encounters[2]["damage"], 30)
            plugin.handle_joymax(plugin.ENTITY_DESPAWN, struct.pack("<I", 83))
            self.assertEqual(evidence.encounters[1]["outcome"], "despawned")
            self.assertEqual(evidence.encounters[1]["end_ms"], 4000)

            clock.return_value = 16
            monsters[82]["model"] = 1934
            start(5, {82: [(40, False)]})
            self.assertEqual(evidence.encounters[2]["outcome"], "model_changed")
            plugin.teleported()
            self.assertEqual(evidence.encounters[3]["outcome"], "scene_changed")
            self.assertEqual(evidence.encounters[3]["end_ms"], 6000)

            clock.return_value = 17
            start(6, {84: [(1, False)]})
            evidence.tick(config, plugin.active_game_frame, 70)
        label = plugin.publisher_text("combat_evidence", plugin.PUBLISHER_LOCALE)
        line = next(call.args[0] for call in plugin.log.call_args_list if label in call.args[0])
        result = json.loads(line[line.index("{"):])
        self.assertEqual(result["totals"]["damage"], 186)
        self.assertEqual(result["unmatched_hits"], 2)
        self.assertEqual(result["monsters"][-1]["outcome"], "sample_ended")
        self.assertEqual(result["monsters"][-1]["end_ms"], 60000)
        self.assertNotIn("Fixture monster", line)
        self.assertEqual(set(result["monsters"][0]),
                         {"model", "first_hit_ms", "last_hit_ms", "end_ms", "hits", "damage", "outcome"})

    def test_native_combat_sample_preserves_unmatched_and_capped_hits_in_diagnostics(self):
        plugin = self.plugin
        evidence = plugin.CombatEvidence()
        evidence.bind(None, 42, 10)
        plugin.get_monsters.return_value = None
        evidence.observe_encounters([plugin.CombatHit(82, 0, 10, False)], 11)
        self.assertEqual(evidence.unmatched_hits, 1)
        plugin.get_monsters.return_value = {82: {"model": 1933}, 83: {"model": 1933}}
        with patch.object(plugin, "COMBAT_EVIDENCE_ENCOUNTER_LIMIT", 1):
            evidence.observe_encounters([plugin.CombatHit(82, 0, 5, False)], 12)
            evidence.observe_encounters([plugin.CombatHit(83, 0, 5, False)], 13)
            plugin.get_monsters.return_value = {}
            evidence.observe_encounters([plugin.CombatHit(83, 0, 5, False)], 14)
        self.assertEqual(len(evidence.encounters), 1)
        self.assertEqual(evidence.encounters[0]["outcome"], "left_view")
        self.assertEqual(evidence.unmatched_hits, 2)
        self.assertEqual(evidence.omitted_hits, 1)

    def test_live_combat_publishes_by_default_on_a_confirmed_report_and_preserves_same_account_encounters(self):
        plugin = self.plugin
        capture = plugin.combat_damage
        publisher = plugin.combat_publisher
        me = dict(plugin.get_character_data(), locale=plugin.VSRO, player_id=42)
        plugin.get_character_data.return_value = me
        plugin.get_monsters.return_value = {82: {"model": 1933, "name": "Native monster"}}
        scope = plugin.event_scope(self.config, me["server"], me["name"], me["account_id"])
        plugin.joined_game()
        confirmed = scope, 50
        plugin.active_game_frame = confirmed
        excluded = dict(self.config, combat_damage_characters=[])
        capture.tick(excluded, confirmed, 10)
        self.assertIsNone(capture.snapshot((scope, plugin.game_epoch)))
        config = self.config
        capture.tick(config, confirmed, 10)
        run = capture.run
        with patch.object(plugin.threading, "Thread") as thread:
            thread.return_value.is_alive.return_value = False
            publisher.tick(config, 10)
            thread.assert_not_called()
            plugin.last_confirmed_game_frame = publisher.frame = confirmed
            publisher.tick(config, 10)
            args = thread.call_args.kwargs["args"]
            self.assertEqual(args[1]["at"], 50)
            self.assertEqual(args[1]["reading"]["damage"], 0)
            self.assertNotIn("hit_metrics", args[1]["reading"])
            self.assertNotIn("direct_rate_window", args[1]["reading"])
            self.assertEqual(args[2], scope[-1])
            thread.reset_mock()
            publisher.tick(config, 11)
            thread.assert_not_called()

            publisher.hit_metrics_frame = confirmed
            publisher.direct_dps_frame = confirmed
            headers = {"X-Sroster-Live-Direct-DPS": "1"}
            self.assertTrue(plugin.ReportCapabilities.from_headers(headers.get).direct_dps)
            started = struct.pack("<BHIIIIB", 1, 0x3002, 714, 42, 11, 82, 1)
            normal = struct.pack("<BII", 0, (150 << 8) | 1, 0)
            critical = struct.pack("<BII", 0, (250 << 8) | 6, 0)
            wall = struct.pack("<BIHH", 7, (600 << 8) | 2, 4, 10)
            hits = (struct.pack("<BBI", 3, 2, 82) + normal + critical + b"\x02"
                    + struct.pack("<I", 83) + wall + b"\x08\x06")
            with patch.object(plugin.time, "monotonic", return_value=11.5):
                plugin.handle_joymax(plugin.COMBAT_CAST_START, started + hits)
                plugin.handle_joymax(plugin.COMBAT_CAST_START, started + hits)
            publisher.tick(config, 11.5)
            reading = thread.call_args.kwargs["args"][1]["reading"]
            self.assertEqual(reading["encounters"][0]["name"], "Native monster")
            self.assertEqual(reading["encounters"][0]["id"], 1)
            self.assertEqual(reading["damage"], 400)
            self.assertEqual(reading["hit_metrics"], {"highest_hit": 250, "critical_hits": 1, "blocked_attacks": 1})
            self.assertEqual(reading["direct_rate_window"],
                             {"elapsed_ms": 1500, "login_damage": 400, "damage_10s": 400})
            thread.reset_mock()
            publisher.tick(config, 12)
            thread.assert_not_called()
            publisher.tick(config, 21)
            self.assertEqual(thread.call_args.kwargs["args"][1]["reading"]["direct_rate_window"]["damage_10s"], 400)
            publisher.tick(config, 22)
            self.assertEqual(thread.call_args.kwargs["args"][1]["reading"]["direct_rate_window"]["damage_10s"], 0)

            prior_epoch = plugin.game_epoch
            plugin.joined_game()
            capture.tick(config, None, 23)
            self.assertIsNone(capture.snapshot((scope, prior_epoch)))
            plugin.active_game_frame = scope, 51
            capture.tick(config, plugin.active_game_frame, 24)
            self.assertEqual(capture.run, run)
            relogged = capture.snapshot((scope, plugin.game_epoch), include_hit_metrics=True)
            self.assertEqual(relogged["encounters"][0]["outcome"], "login_changed")
            self.assertEqual(relogged["hit_metrics"], reading["hit_metrics"])
            self.assertEqual(capture.snapshot((scope, plugin.game_epoch), rate_at=25)["direct_rate_window"],
                             {"elapsed_ms": 1000, "login_damage": 0, "damage_10s": 0})
            self.assertIsNone(reading["encounters"][0]["outcome"])
            capture.tick(dict(config, live_measurement_characters=[]), plugin.active_game_frame, 26)
            self.assertIsNone(capture.snapshot((scope, plugin.game_epoch)))

    def test_combat_target_matches_the_confirmed_native_selection_and_current_vitals(self):
        plugin = self.plugin
        capture = plugin.combat_damage
        publisher = plugin.combat_publisher
        me = dict(plugin.get_character_data(), locale=plugin.VSRO, player_id=42)
        plugin.get_character_data.return_value = me
        scope = plugin.event_scope(self.config, me["server"], me["name"], me["account_id"])
        config = dict(self.config, combat_damage_characters=self.config["characters"])
        monsters = {82: {"model": 1933, "name": "Native monster", "hp": 850, "max_hp": 900},
                    83: {"model": 1933, "name": "Native monster", "hp": 480, "max_hp": 900}}
        plugin.get_monsters.return_value = monsters
        plugin.joined_game()
        frame = scope, 50
        plugin.active_game_frame = plugin.last_confirmed_game_frame = publisher.frame = frame
        capture.tick(config, frame, 10)

        def reading():
            return capture.snapshot((scope, plugin.game_epoch), include_target=True)

        def select(uid):
            self.assertTrue(plugin.handle_joymax(0xB045, struct.pack("<BIB", 1, uid, 0)))

        with patch.object(plugin.time, "monotonic", return_value=11):
            self.assertNotIn("target", reading())
            select(82)
            expected = {"state": "monster", "model": 1933, "name": "Native monster", "hp": 850, "max_hp": 900}
            self.assertEqual(reading()["target"], expected)
            monsters[82]["hp"] = 0
            self.assertEqual(reading()["target"]["hp"], 0)
            select(83)
            self.assertEqual(reading()["target"], dict(expected, hp=480))
            monsters[83]["hp"] = 1000
            self.assertIsNone(reading()["target"]["hp"])
            monsters[83]["hp"] = 480
            plugin.get_monsters.return_value = None
            self.assertNotIn("target", reading())
            plugin.get_monsters.return_value = monsters
            self.assertEqual(reading()["target"]["hp"], 480)

            with patch.object(plugin.threading, "Thread") as thread:
                thread.return_value.is_alive.return_value = False
                publisher.tick(config, 11)
                self.assertNotIn("target", thread.call_args.kwargs["args"][1]["reading"])
                publisher.target_frame = frame
                publisher.tick(config, 11.5)
                self.assertEqual(thread.call_args.kwargs["args"][1]["reading"]["target"], dict(expected, hp=480))

            plugin.handle_joymax(0x3016, struct.pack("<I", 83))
            self.assertEqual(reading()["target"], {"state": "none"})
            self.assertEqual(reading()["target"], {"state": "none"})  # Same UID in the phBot cache cannot revive it.
            select(82)
            plugin.handle_joymax(0xB04B, b"\x01")
            self.assertEqual(reading()["target"], {"state": "none"})
            select(99)
            self.assertEqual(reading()["target"], {"state": "none"})
            plugin.handle_joymax(0xB045, b"\x01")
            self.assertNotIn("target", reading())
            select(82)
            plugin.teleported()
            self.assertNotIn("target", reading())
            select(82)
            plugin.joined_game()
            capture.tick(config, None, 12)
            capture.tick(config, (scope, 51), 13)
            self.assertNotIn("target", reading())

    def test_combat_archive_keeps_evicted_encounters_until_the_matching_run_is_acknowledged(self):
        plugin = self.plugin
        capture = plugin.combat_damage
        publisher = plugin.combat_publisher
        me = dict(plugin.get_character_data(), locale=plugin.VSRO, player_id=42)
        plugin.get_character_data.return_value = me
        plugin.get_monsters.return_value = {82: {"model": 1933}, 83: {"model": 1933}}
        scope = plugin.event_scope(self.config, me["server"], me["name"], me["account_id"])
        plugin.joined_game()
        confirmed = scope, 50
        plugin.active_game_frame = plugin.last_confirmed_game_frame = publisher.frame = confirmed
        config = dict(self.config, combat_damage_characters=self.config["characters"])
        capture.tick(config, confirmed, 10)

        def hit(cast, target):
            start = struct.pack("<BHIIIIB", 1, 0x3002, 714, 42, cast, target, 1)
            damage = struct.pack("<BBIBII", 1, 1, target, 0, (250 << 8) | 1, 0)
            plugin.handle_joymax(plugin.COMBAT_CAST_START, start + damage)

        with patch.object(plugin, "COMBAT_EVIDENCE_ENCOUNTER_LIMIT", 1), \
             patch.object(plugin.time, "monotonic", return_value=11), \
             patch.object(plugin.threading, "Thread") as worker:
            worker.return_value.is_alive.return_value = False
            hit(1, 82)
            hit(2, 83)
            reading = capture.snapshot((scope, plugin.game_epoch))
            self.assertEqual([row["id"] for row in reading["encounters"]], [2])
            self.assertEqual(reading["omitted_hits"], 1)
            plugin.handle_joymax(plugin.ENTITY_DESPAWN, struct.pack("<I", 83))
            plugin.handle_joymax(plugin.ENTITY_DESPAWN, struct.pack("<I", 82))
            publisher.tick(config, 11)
            self.assertNotIn("archive", worker.call_args.kwargs["args"][1])
            publisher.archive_frame = confirmed
            publisher.tick(config, 11.5)
            args = worker.call_args.kwargs["args"]
            archived = args[1]["archive"]
            self.assertEqual(archived["run"], capture.run)
            self.assertEqual([(row["sequence"], row["encounter"]["id"]) for row in archived["rows"]], [(1, 2), (2, 1)])
            with patch.object(plugin, "post", side_effect=OSError("failed")):
                publisher.send(*args)
            self.assertEqual(list(capture.pending_encounters), [1, 2])
            with patch.object(plugin, "post") as post:
                publisher.send(*args)
            post.assert_called_once_with(config, args[1], "telemetry/combat", scope[-1])
            self.assertEqual(capture.pending_encounters, {})

            capture.bind((scope, plugin.game_epoch), 42, 15)
            capture.pending_encounters[1] = {"id": 1}
            with patch.object(plugin, "post"):
                publisher.send(*args)
            self.assertEqual(capture.pending_encounters, {1: {"id": 1}})

    def test_party_packet_vitals_and_partial_snapshots_require_current_member_identity(self):
        plugin = self.plugin
        me = dict(plugin.get_character_data(), locale=plugin.VSRO)
        plugin.get_character_data.return_value = me
        scope = plugin.event_scope(self.config, me["server"], me["name"], me["account_id"])
        plugin.active_game_frame = (scope, 50)
        session = (scope, plugin.game_epoch)
        native = {71: {"name": "Blade", "player_id": 11},
                  75: {"name": "Scout", "player_id": 0}}
        plugin.get_party.return_value = native

        def member(member_id, name, vitals, region):
            label = name.encode("ascii")
            return (struct.pack("<BIH", 0x35, member_id, len(label)) + label
                    + struct.pack("<IBH", 1907, vitals, region) + bytes(10))

        def options(party, leader):
            plugin.handle_joymax(plugin.PARTY_MATCHED, struct.pack("<BIIB", 1, party, leader, 7))

        def vitals(member_id, amounts):
            plugin.handle_joymax(plugin.PARTY_UPDATED, struct.pack("<BIBB", 6, member_id, 4, amounts))

        def observed(name="Scout", login=session):
            return next(row for row in plugin.party_roster(native, me, login) if row["name"] == name)

        # The options block can precede a separately masked member list.
        options(300, 71)
        self.assertIsNone(observed()["leader"])
        members = member(71, "Blade", 0x89, 25000) + member(75, "Scout", 0x36, 25001)
        plugin.handle_joymax(plugin.PARTY_MATCHED, struct.pack("<BIB", 2, 300, 2) + members)
        self.assertEqual((observed()["hp"], observed()["mp"]), (6, 3))
        self.assertIs(observed()["leader"], False)

        formation = plugin.party_observation.formation_epoch
        options(300, 75)
        self.assertEqual(plugin.party_observation.formation_epoch, formation)
        self.assertIs(observed()["leader"], True)
        self.assertEqual(observed()["remote_region"], 25001)
        vitals(75, 0xA0)
        self.assertEqual((observed()["hp"], observed()["mp"]), (0, 10))
        self.assertEqual(observed()["remote_region"], 25001)
        native[75]["hp_percent"] = 7
        self.assertEqual((observed()["hp"], observed()["mp"]), (7, 10))
        del native[75]["hp_percent"]
        vitals(75, 0xF4)
        self.assertEqual((observed()["hp"], observed()["mp"]), (4, None))

        native[75]["name"] = "New member"
        vitals(75, 0xA5)
        self.assertIsNone(observed("New member")["hp"])
        self.assertIsNone(observed("New member")["leader"])
        native[75]["name"] = "Scout"
        self.assertIsNone(observed()["hp"])
        vitals(75, 0xA4)
        self.assertIsNone(observed(login=(scope, plugin.game_epoch + 1))["hp"])
        options(301, 75)
        self.assertGreater(plugin.party_observation.formation_epoch, formation)
        self.assertIsNone(observed()["hp"])
        self.assertNotIn("remote_region", observed())
        self.assertIsNone(observed()["leader"])

    def test_cave_layers_keep_the_observers_sampled_height_until_recaptured(self):
        plugin = self.plugin
        me = plugin.get_character_data()
        scope = plugin.event_scope(self.config, "Legion", "Blade", me["account_id"])
        plugin.last_confirmed_game_frame = plugin.active_game_frame = (scope, 50)
        publisher = self.scripted_measurement_publisher()
        position = {"region": 32769, "x": 20, "y": 30, "z": -10}
        plugin.get_party.return_value = {1: {"name": "Scout", "player_id": 22, "x": 21, "y": 31}}
        with patch.object(plugin.phBot, "get_position", create=True, return_value=position), \
             patch.object(publisher, "publish_inventory"), \
             patch.object(plugin.threading, "Thread") as thread:
            thread.return_value.is_alive.return_value = False
            publisher.tick(self.config, 1)
            body = thread.call_args.kwargs["args"][1]
            self.assertEqual(body["map_observer"], position)
            self.assertEqual(body["party"][0]["region"], 32769)
            position["z"] = 12
            publisher.tick(self.config, 1.5)
            body = thread.call_args.kwargs["args"][1]
            self.assertEqual(body["position"]["z"], 12)
            self.assertEqual(body["map_observer"]["z"], -10)
            publisher.tick(self.config, 2)
            body = thread.call_args.kwargs["args"][1]
            self.assertEqual(body["map_observer"], position)

    def test_focused_live_actors_follow_native_movement_and_independent_availability(self):
        plugin = self.plugin
        me = plugin.get_character_data()
        scope = plugin.event_scope(self.config, "Legion", "Blade", me["account_id"])
        plugin.last_confirmed_game_frame = plugin.active_game_frame = (scope, 50)
        publisher = self.scripted_measurement_publisher()
        observer = {"region": 25000, "x": 6428.2, "y": 1086.7, "z": 0}
        plugin.get_party.return_value = {1: {"name": "Bard", "player_id": 7, "x": 6426, "y": 1088}}
        visitor = {"name": "Visitor", "region": 25000, "x": 6429, "y": 1086, "_spawn_position_estimated": True}
        monsters = {17: {"name": "Mangyang", "region": 25000, "x": 6430, "y": 1087, "model": 1933, "level": 1, "hp": 40}}
        plugin.get_monsters.return_value = monsters
        with patch.object(plugin.phBot, "get_position", create=True, return_value=observer), \
             patch.object(plugin.phBot, "get_players", create=True, return_value=None), \
             patch.object(plugin.nearby_spawns, "snapshot", return_value={
                 7: {**visitor, "name": "Bard"}, 9: visitor, 11: {**visitor, "name": "Blade"},
                 12: {**visitor, "name": "Bad estimate", "region": 32769},
             }) as spawns, patch.object(publisher, "publish_inventory"), \
             patch.object(plugin.threading, "Thread") as thread:
            thread.return_value.is_alive.return_value = False
            publisher.tick(self.config, 1)
            self.assertTrue(spawns.call_args.kwargs["positions_only"])
            self.assertEqual(thread.call_args.kwargs["args"][1]["values"]["mobs"], ["Mangyang"])
            first = thread.call_args.kwargs["args"][1]["nearby"]
            self.assertEqual(first, {
                "region": 25000, "x": 6428.2, "y": 1086.7,
                "players": [{"name": "Visitor", "region": 25000, "x": 6429, "y": 1086, "estimated": True}],
                "monsters": [{"name": "Mangyang", "region": 25000, "x": 6430, "y": 1087, "model": 1933, "level": 1}],
            })
            monsters[17]["x"] += 2
            publisher.tick(self.config, 2)
            self.assertEqual(thread.call_count, 2)
            changed = thread.call_args.kwargs["args"][1]
            self.assertEqual(changed["at"], 50)
            self.assertEqual(changed["nearby"]["monsters"][0]["x"], 6432)
            self.assertEqual(changed["nearby"]["players"], first["players"])
            visitor["x"] += 1
            publisher.tick(self.config, 3)
            self.assertEqual(thread.call_args.kwargs["args"][1]["nearby"]["players"][0]["x"], 6430)
            spawns.return_value = {}
            plugin.get_monsters.return_value = None
            publisher.tick(self.config, 4)
            self.assertIsNone(thread.call_args.kwargs["args"][1]["values"]["mobs"])
            self.assertEqual(thread.call_args.kwargs["args"][1]["nearby"], {"region": 25000, "x": 6428.2, "y": 1086.7, "players": []})
            spawns.return_value = None
            plugin.get_monsters.return_value = {}
            publisher.tick(self.config, 5)
            self.assertEqual(thread.call_args.kwargs["args"][1]["values"]["mobs"], [])
            self.assertEqual(thread.call_args.kwargs["args"][1]["nearby"], {"region": 25000, "x": 6428.2, "y": 1086.7, "monsters": []})

    def test_live_trace_choices_use_the_current_native_visibility_and_opt_in(self):
        plugin = self.plugin
        me = plugin.get_character_data()
        scope = plugin.event_scope(self.config, "Legion", "Blade", me["account_id"])
        plugin.last_confirmed_game_frame = plugin.active_game_frame = (scope, 50)
        config = dict(self.config, command_characters=[{"server": "Legion", "name": "Blade", "actions": ["start_trace"]}])
        publisher = self.scripted_measurement_publisher()
        region = plugin.outdoor_map_region(180, 100)
        observer = {"region": region, "x": 180, "y": 100, "z": 0}
        visitor = {"name": "Native Visitor", "region": region, "x": 181, "y": 100, "_spawn_life_state": 1}
        plugin.get_party.return_value = None
        with patch.object(plugin.phBot, "start_trace", create=True), \
             patch.object(plugin.phBot, "get_position", create=True, return_value=observer), \
             patch.object(plugin.phBot, "get_players", create=True, return_value=None) as players, \
             patch.object(plugin.nearby_spawns, "snapshot", return_value={9: visitor}) as spawns, \
             patch.object(publisher, "publish_inventory"), patch.object(plugin.threading, "Thread") as thread:
            thread.return_value.is_alive.return_value = False

            def read(current, tick):
                publisher.tick(current, tick)
                upload = thread.call_args.kwargs["args"][1]
                self.assertEqual(upload["at"], 50)
                return {key: value for key, value in upload["values"].items() if key.startswith("trace_targets")}

            self.assertEqual(read(config, 1), {"trace_targets": ["Native Visitor"], "trace_targets_source": "spawns"})
            self.assertTrue(spawns.call_args.kwargs["positions_only"])
            visitor["_spawn_life_state"] = 2
            self.assertEqual(read(config, 2), {"trace_targets": [], "trace_targets_source": "spawns"})
            spawns.return_value = None
            self.assertEqual(read(config, 3), {"trace_targets": None})
            players.return_value = {9: {"name": "Current Native Name"}}
            self.assertEqual(read(config, 4), {"trace_targets": ["Current Native Name"], "trace_targets_source": "nearby"})
            self.assertEqual(read(dict(config, command_characters=[]), 4.5), {})

    def test_live_reverse_observes_carried_scrolls_and_party_from_the_existing_native_sample(self):
        plugin = self.plugin
        me = plugin.get_character_data()
        scope = plugin.event_scope(self.config, "Legion", "Blade", me["account_id"])
        confirmed = scope, 50
        plugin.last_confirmed_game_frame = plugin.active_game_frame = confirmed
        entry = {"server": "Legion", "name": "Blade", "actions": ["reverse_return"],
                 "reverse_party": True, "reverse_places": ["Native place"]}
        config = dict(self.config, command_characters=[entry])
        publisher = self.scripted_measurement_publisher()
        inventory = plugin.get_inventory.return_value
        slot = {"servername": plugin.REVERSE_SCROLL, "quantity": 3}
        inventory["items"][14] = slot
        plugin.get_party.return_value = {1: {"name": "BLADE"}, 2: {"name": "Bard", "hp_percent": 8},
                                       3: {"name": "Down", "hp_percent": 0}}
        plugin.get_inventory.reset_mock()
        plugin.get_party.reset_mock()
        with patch.object(plugin.phBot, "reverse_return", create=True), \
             patch.object(publisher, "publish_inventory"), patch.object(plugin.threading, "Thread") as thread:
            thread.return_value.is_alive.return_value = False

            def sample(config, tick):
                publisher.tick(config, tick)
                upload = thread.call_args.kwargs["args"][1]
                self.assertEqual(upload["at"], 50)
                return {key: value for key, value in upload["values"].items() if key.startswith("reverse_")}

            self.assertEqual(sample(config, 1), {"reverse_scrolls": 3, "reverse_busy": False,
                                                 "reverse_party_targets": ["Bard"]})
            plugin.get_inventory.assert_called_once_with()
            plugin.get_party.assert_called_once_with()
            slot["quantity"] = 2
            plugin.get_party.return_value.clear()
            plugin.next_reverse = 2.5
            self.assertEqual(sample(config, 2), {"reverse_scrolls": 2, "reverse_busy": True,
                                                 "reverse_party_targets": []})
            inventory["items"][14] = {}
            plugin.get_party.return_value = None
            self.assertEqual(sample(config, 3), {"reverse_scrolls": 0, "reverse_busy": False})
            plugin.get_inventory.return_value = None
            self.assertEqual(sample(config, 4), {})
            plugin.get_inventory.return_value = inventory
            self.assertEqual(sample(config, 5), {"reverse_scrolls": 0, "reverse_busy": False})
            self.assertEqual(sample(dict(config, command_characters=[]), 5.5), {})

    def test_pet_deaths_require_current_ownership_and_match_native_sources_once(self):
        plugin = self.plugin
        now = int(time.time())
        scope = plugin.event_scope(self.config, "Legion", "Blade", 17)
        frame = (scope, now)
        plugin.active_game_frame = plugin.last_confirmed_game_frame = frame
        plugin.active_config = self.config
        wolf = {"type": "wolf", "model": 23, "hp": 900, "hp_max": 1000, "name": "Owned wolf"}
        pick = {"type": "pick", "model": 24, "hp": 0, "name": "", "servername": "COS_P_NATIVE"}
        horse = {"type": "horse", "model": 25, "hp": 80, "name": "Owned horse"}
        pets = {11: wolf, 12: pick, 13: horse}
        plugin.get_character_data.return_value["locale"] = plugin.VSRO

        def state(uid, value, kind=0):
            return plugin.handle_joymax(plugin.ENTITY_STATE, struct.pack("<IBB", uid, kind, value))

        def receipts():
            return [event for _, event, _ in plugin.event_buffer if event["kind"] == "transport_death"]

        with patch.object(plugin.time, "monotonic", return_value=10) as clock, \
             patch.object(plugin.phBot, "get_monster", create=True, return_value={
                 "name": "Native pickup pet", "servername": "COS_P_NATIVE"}), \
             patch.object(plugin.phBot, "get_pets", create=True, return_value=pets), \
             patch.object(plugin.threading, "Thread") as thread:
            thread.return_value.is_alive.return_value = False
            publisher = self.scripted_measurement_publisher()
            publisher.tick(self.config, 10)
            state(90, 2)  # An unrelated actor died next to the reporter.
            state(11, 2, kind=1)
            plugin.handle_joymax(plugin.ENTITY_STATE, struct.pack("<IBB", 11, 0, 2) + b"\x00")
            state(12, 3)  # A despawn or expiry is not a death.
            self.assertEqual(receipts(), [])
            plugin.pet_deaths.observe(frame, pets, plugin.VSRO, 10.5)

            clock.return_value = 11
            state(11, 2)
            state(11, 2)
            wolf["hp"] = 0
            publisher.tick(self.config, 11)
            plugin.handle_event(3, "11")
            self.assertEqual([event["label"] for event in receipts()], ["Owned wolf"])
            state(12, 2)
            plugin.handle_joymax(plugin.ENTITY_DESPAWN, struct.pack("<I", 12))
            plugin.handle_event(3, "12")
            state(13, 2)
            plugin.handle_event(3, "13")
            plugin.handle_event(3, "13")
            self.assertEqual([event["label"] for event in receipts()], ["Owned wolf", "Native pickup pet", "Owned horse"])

            clock.return_value = 12
            wolf["hp"] = 100
            publisher.tick(self.config, 12)
            clock.return_value = 13
            wolf["hp"] = 0
            publisher.tick(self.config, 13)
            self.assertEqual([event["label"] for event in receipts()].count("Owned wolf"), 2)
            self.assertEqual(len({event["id"] for event in receipts()}), 4)
            session = plugin.game_session_id(plugin.game_epoch)
            self.assertTrue(all(event["pet_session"] == session for event in receipts()))
            self.assertTrue(all(set(event) == {"id", "at", "kind", "label", "pet_session"} for event in receipts()))

            plugin.live_game_events.tick(self.config, 13)
            self.assertEqual(thread.call_args.kwargs["args"][-1], receipts())
            plugin.teleported()
            state(12, 2)
            self.assertEqual(len(receipts()), 4)
            plugin.joined_game()
            report = {"at": now + 1, "game_session": plugin.game_session_id(plugin.game_epoch)}
            with patch.object(plugin, "deliver_events") as deliver:
                plugin.publish_events(self.config, report, scope)
                deliver.assert_not_called()

    def test_pet_health_fallback_does_not_join_across_unavailable_or_changed_readings(self):
        plugin = self.plugin
        frame = (plugin.event_scope(self.config, "Legion", "Blade", 17), int(time.time()))
        plugin.active_game_frame = frame
        observer = plugin.pet_deaths
        wolf = {"type": "wolf", "model": 23, "hp": 90}
        gone = {"type": "fellow", "model": 25, "hp": 0}
        observer.observe(frame, {1: wolf}, 18, 10)
        plugin.handle_joymax(plugin.ENTITY_STATE, struct.pack("<IBB", 1, 0, 2))
        observer.observe(frame, None, 18, 11)
        observer.observe(frame, {1: {**wolf, "hp": 0}}, 18, 12)
        observer.observe(frame, {1: wolf}, 18, 13)
        observer.observe(frame, {1: gone}, 18, 14)
        observer.observe(frame, {1: wolf}, 18, 15)
        observer.observe(frame, {1: {**wolf, "hp": 0}}, 18, 20)
        self.assertEqual(list(plugin.event_buffer), [])
        observer.observe(frame, {1: wolf}, 18, 21)
        observer.observe(frame, {1: {**wolf, "hp": 0}}, 18, 22)
        self.assertEqual(len(plugin.event_buffer), 1)
        plugin.handle_event(3, "108")
        plugin.handle_event(3, "108")
        self.assertEqual(len(plugin.event_buffer), 2)
        _, transport, _ = plugin.event_buffer[-1]
        self.assertEqual(transport["pet_session"], plugin.game_session_id(plugin.game_epoch))
        self.assertNotIn("label", transport)

    def test_monster_names_rank_native_sightings_with_stable_ties(self):
        rows = {index: {"name": name, "model": 100 + index} for index, name in
                enumerate(["First", "Second", "Third", "Fourth", "Fifth", "Fifth"])}
        expected = ["Fifth", "First", "Second", "Third"]
        self.assertEqual(self.plugin.nearby_monster_names(rows), expected)
        with patch.object(self.plugin, "get_monsters", return_value=rows):
            self.assertEqual(self.plugin.collect(self.plugin.get_character_data())["mobs"], expected)
        self.assertIsNone(self.plugin.nearby_monster_names({4: {"model": 170}}))

    def test_focused_live_objects_preserve_ground_instances_and_disappear_independently(self):
        plugin = self.plugin
        me = plugin.get_character_data()
        scope = plugin.event_scope(self.config, "Legion", "Blade", me["account_id"])
        plugin.last_confirmed_game_frame = plugin.active_game_frame = (scope, 50)
        publisher = self.scripted_measurement_publisher()
        observer = {"region": 25000, "x": 6428.2, "y": 1086.7, "z": 0}
        npc = {"name": "Jangan", "region": 25000, "x": 6426, "y": 1087}
        first = {"name": "Blade", "region": 25000, "x": 6429, "y": 1087, "model": 4085,
                 "plus": 2, "blue": True, "can_pick": False}
        second = {**first, "x": 6430, "plus": 0, "blue": False, "can_pick": True}
        with patch.object(plugin.phBot, "get_position", create=True, return_value=observer) as position, \
             patch.object(plugin.phBot, "get_npcs", create=True, return_value={22: npc}) as npcs, \
             patch.object(plugin.phBot, "get_drops", create=True, return_value={314: second, 123: first}) as drops, \
             patch.object(publisher, "publish_inventory"), patch.object(plugin.threading, "Thread") as thread:
            thread.return_value.is_alive.return_value = False
            publisher.tick(self.config, 1)
            self.assertEqual(thread.call_args.kwargs["args"][1]["nearby_objects"], {"npcs": [npc], "drops": [first, second]})
            drops.return_value = {123: first, 314: second}
            publisher.tick(self.config, 2)
            self.assertEqual(thread.call_count, 1)
            drops.return_value = {314: second}
            publisher.tick(self.config, 3)
            changed = thread.call_args.kwargs["args"][1]
            self.assertEqual(changed["at"], 50)
            self.assertEqual(changed["nearby_objects"], {"npcs": [npc], "drops": [second]})
            npcs.return_value, drops.return_value = None, {}
            publisher.tick(self.config, 4)
            self.assertEqual(thread.call_args.kwargs["args"][1]["nearby_objects"], {"drops": []})
            npcs.return_value, drops.return_value = {22: npc}, {314: second}
            publisher.tick(self.config, 5)
            position.return_value = None
            publisher.tick(self.config, 5.5)
            self.assertNotIn("nearby_objects", thread.call_args.kwargs["args"][1])

    def test_oversized_focused_actors_preserve_live_measurements_and_other_layers(self):
        plugin = self.plugin
        marker = {"name": "標" * 120, "region": 25000, "x": 6428, "y": 1086}
        position = {"region": 25000, "x": 6428, "y": 1086, "z": 0}
        core = {"server": "Legion", "name": "Blade", "at": 50, "values": {"hp": 0}, "position": position}
        nearby = {"region": 25000, "x": 6428, "y": 1086, "monsters": [marker] * 128}
        nearby_objects = {"npcs": []}
        pets = {"rows": []}
        client = MagicMock()
        client.open.return_value.__enter__.return_value.status = 204
        with patch.object(plugin, "publisher_client", return_value=client):
            plugin.post(self.config, {**core, "nearby": nearby, "nearby_objects": nearby_objects, "pets": pets}, "telemetry/live")
            self.assertEqual(json.loads(client.open.call_args.args[0].data), {**core, "nearby_objects": nearby_objects, "pets": pets})
            small_actors = {**nearby, "monsters": []}
            plugin.post(self.config, {**core, "nearby": small_actors, "nearby_objects": {"drops": [marker] * 128}}, "telemetry/live")
            self.assertEqual(json.loads(client.open.call_args.args[0].data), {**core, "nearby": small_actors})

    def test_live_inventory_sends_complete_native_changes_while_vitals_retries(self):
        plugin = self.plugin
        me = plugin.get_character_data()
        scope = plugin.event_scope(self.config, "Legion", "Blade", me["account_id"])
        plugin.last_confirmed_game_frame = plugin.active_game_frame = (scope, 50)
        publisher = self.scripted_measurement_publisher()
        publisher.retry_after = 30
        bag = plugin.get_inventory.return_value
        slots = bag["items"]
        slots[8] = {}
        slots[15] = {}
        session = plugin.game_session_id(plugin.game_epoch)
        with patch.object(plugin.threading, "Thread") as thread, patch.object(plugin.time, "time", return_value=55) as wall:
            thread.return_value.is_alive.return_value = False
            publisher.inventory_worker = MagicMock()
            publisher.inventory_worker.is_alive.return_value = True
            publisher.tick(self.config, 1)
            thread.assert_not_called()
            publisher.inventory_worker.is_alive.return_value = False
            wall.return_value = 56
            publisher.tick(self.config, 1.1)
            body = thread.call_args.kwargs["args"][1]
            self.assertEqual(thread.call_args.kwargs["target"], publisher.send_inventory)
            self.assertEqual((body["server"], body["name"], body["game_session"], body["at"], body["sequence"]),
                             ("Legion", "Blade", session, 50, 1))
            self.assertEqual(body["observed_at"], 55)
            self.assertEqual(body["carried"], {"size": 16, "items": [
                {"slot": 13, "name": "HP potion", "model": 8, "code": "ITEM_ETC_HP_POTION_01", "quantity": 19},
            ]})
            self.assertEqual(body["equipment"]["items"][0]["slot"], 6)
            self.assertEqual(body["equipment"]["items"][0]["durability"], 98)
            with patch.object(plugin.phBot, "get_locale", create=True, return_value=plugin.VSRO):
                self.assertTrue(plugin.live_inventory_snapshot(self.config, "Legion", bag)["equipment"]["job_slot_observed"])
            publisher.tick(self.config, 1.5)
            thread.assert_called_once()
            plugin.get_inventory.assert_called_once()

            slots[14], slots[13] = slots[13], None
            publisher.tick(self.config, 2)
            body = thread.call_args.kwargs["args"][1]
            self.assertEqual(body["sequence"], 2)
            self.assertEqual(body["observed_at"], 56)
            self.assertEqual(body["carried"]["items"][0]["slot"], 14)
            bag["items"] = slots[:-1]
            publisher.tick(self.config, 3)
            self.assertEqual(thread.call_count, 2)
            bag["items"] = slots
            publisher.tick(self.config, 4)
            self.assertEqual(thread.call_count, 2)
            publisher.tick(self.config, 5)
            self.assertEqual(thread.call_args.kwargs["args"][1]["sequence"], 3)

            plugin.active_game_frame = (scope, 51)
            publisher.tick(self.config, 5.5)
            self.assertEqual(thread.call_count, 3)
            plugin.last_confirmed_game_frame = (scope, 51)
            slots[14] = {}
            publisher.tick(self.config, 5.5)
            body = thread.call_args.kwargs["args"][1]
            self.assertEqual((body["at"], body["sequence"]), (51, 4))
            self.assertEqual(body["carried"], {"size": 16, "items": []})
            slots[14] = {"model": 123}
            self.assertIsNone(plugin.live_inventory_snapshot(self.config, "Legion", bag))

    def test_inventory_renewal_carries_only_fresh_acknowledged_equivalent_native_reads(self):
        plugin = self.plugin
        publisher = plugin.LiveMeasurementPublisher()
        scope = plugin.event_scope(self.config, "Legion", "Blade", 17)
        confirmed = scope, 100
        publisher.inventory_renewal_frame = confirmed
        session = plugin.game_session_id(plugin.game_epoch)
        bag = {"size": 112, "items": [{"slot": n, "name": "Potion", "quantity": 80} for n in range(13, 112)]}
        inventory = {"carried": bag, "equipment": {"size": 13, "items": []}, "containers": {"pickup_pet": None}}

        def immediate(*, target, args, daemon):
            return SimpleNamespace(start=lambda: target(*args), is_alive=lambda: False)

        connection = MagicMock()
        connection.getstatus.return_value = 101
        connection.recv.return_value = '{"status":204}'
        transport = MagicMock(WebSocketException=RuntimeError)
        transport.create_connection.return_value = connection
        with patch.object(plugin, "websocket", transport), patch.object(plugin.threading, "Thread", side_effect=immediate), \
             patch.object(plugin.time, "monotonic") as now, patch.object(plugin.time, "time") as wall:
            def send(at, current=inventory, observed=None):
                wall.return_value = now.return_value = at
                publisher.inventory, publisher.inventory_observed_at = current, observed if observed is not None else at
                before = connection.send.call_count
                publisher.publish_inventory(self.config, confirmed, session, at)
                if connection.send.call_count != before:
                    return json.loads(connection.send.call_args.args[0])["payload"]

            first = send(101)
            self.assertEqual(first["carried"], bag)
            self.assertIsNone(send(103))
            self.assertIsNone(send(104, observed=101))
            self.assertIsNone(send(105, observed=101))
            renewal = send(106)
            self.assertEqual(renewal, {"server": "Legion", "name": "Blade", "at": 100, "game_session": session,
                                       "sequence": 2, "renew_sequence": 1, "observed_at": 106})
            self.assertLess(len(plugin.payload_bytes(renewal)), len(plugin.payload_bytes(first)) // 10)
            self.assertEqual(send(110)["renew_sequence"], 2)
            # Empty and missing are distinct. A lost or rejected ACK requires a new full baseline.
            empty = dict(inventory, containers={"pickup_pet": {"size": 4, "items": []}})
            self.assertEqual(send(111, empty)["containers"], empty["containers"])
            omitted = {key: value for key, value in inventory.items() if key != "containers"}
            self.assertEqual(send(112, omitted)["carried"], bag)
            connection.recv.return_value = '{"status":409}'
            self.assertEqual(send(115, omitted)["renew_sequence"], 5)
            connection.recv.return_value = '{"status":204}'
            self.assertEqual(send(116, omitted)["carried"], bag)
            self.assertEqual(send(119, omitted)["renew_sequence"], 7)
            with patch.object(plugin, "post", return_value=None):
                send(122, omitted)
            self.assertEqual(send(123, omitted)["carried"], bag)

            # An unreadable bag cannot renew any prior carried contents.
            self.assertIsNone(send(126, None))
            partial = {"containers": {"pickup_pet": None}}
            self.assertEqual(send(127, partial)["containers"], partial["containers"])
            self.assertNotIn("renew_sequence", send(130, partial))
            self.assertEqual(send(131)["carried"], bag)
            confirmed = scope, 132
            publisher.inventory_renewal_frame = confirmed
            self.assertEqual(send(133)["carried"], bag)
            session = plugin.game_session_id(plugin.game_epoch + 1)
            self.assertEqual(send(134)["carried"], bag)
            publisher.inventory_renewal_frame = None
            self.assertNotIn("renew_sequence", send(137))

    def test_size_limited_inventory_acknowledgement_cannot_start_a_compact_lease(self):
        plugin = self.plugin
        https = MagicMock()
        https.open.return_value.__enter__.return_value.status = 204
        complete = {"carried": {"size": 32, "items": [{"slot": 13, "name": "Potion",
                                                        "facts": {"requirements": "x" * 270000}}]},
                    "equipment": {"size": 13, "items": []}}
        with patch.object(plugin, "publisher_client", return_value=https):
            self.assertIs(plugin.post(self.config, complete, "telemetry/inventory"), False)
            body = json.loads(https.open.call_args.args[0].data)
            self.assertNotIn("requirements", body["carried"]["items"][0]["facts"])
            self.assertIs(plugin.post(self.config, body, "telemetry/inventory"), True)
        publisher = plugin.LiveMeasurementPublisher()
        identity = publisher.last_inventory = object()
        with patch.object(plugin, "post", return_value=False):
            publisher.send_inventory(self.config, {"sequence": 1, "observed_at": 50}, b"credential", identity)
        self.assertIsNone(publisher.acknowledged_inventory)

    def test_native_move_refreshes_carried_inventory_on_the_next_scalar_sample(self):
        plugin = self.plugin
        scope = plugin.event_scope(self.config, "Legion", "Blade", 17)
        plugin.last_confirmed_game_frame = plugin.active_game_frame = (scope, 50)
        publisher = plugin.live_measurements
        publisher.retry_after = 30
        bag = plugin.get_inventory.return_value["items"]
        with patch.object(plugin.threading, "Thread") as thread, patch.object(plugin.time, "time", return_value=55):
            thread.return_value.is_alive.return_value = False
            publisher.tick(self.config, 1)
            thread.assert_called_once()
            bag[13], bag[14] = None, bag[13]
            plugin.handle_joymax(0xB034, bytes((1, 0, 13, 14, 0, 0, 0)))
            publisher.tick(self.config, 1.5)
            thread.assert_called_once()
            publisher.tick(self.config, 2)
            self.assertEqual(thread.call_count, 2)
            frame = thread.call_args.kwargs["args"][1]
            self.assertEqual(frame["at"], 50)
            self.assertEqual(frame["carried"]["items"][0]["slot"], 14)

    def test_live_cargo_is_independent_of_carried_inventory_and_requires_complete_readers(self):
        plugin = self.plugin
        me = plugin.get_character_data()
        scope = plugin.event_scope(self.config, "Legion", "Blade", me["account_id"])
        plugin.last_confirmed_game_frame = plugin.active_game_frame = (scope, 50)
        publisher = self.scripted_measurement_publisher()
        publisher.retry_after = 30
        plugin.get_inventory.return_value = None
        native_item = {"name": "Native potion", "model": 8, "servername": "ITEM_ETC_HP_POTION_01", "quantity": 3}
        pets = {10: {"type": "pick", "model": 7493, "items": [None, native_item]},
                12: {"type": "transport", "items": [{}]}}
        with patch.object(plugin.threading, "Thread") as thread, \
             patch.object(plugin.phBot, "get_pets", return_value=pets, create=True) as pet_reader, \
             patch.object(plugin.phBot, "get_job_pouch", return_value={"size": 4, "items": []}, create=True) as pouch:
            thread.return_value.is_alive.return_value = False
            publisher.tick(self.config, 1)
            thread.assert_not_called()
            publisher.cargo_frame = plugin.last_confirmed_game_frame
            publisher.tick(self.config, 2)
            first = thread.call_args.kwargs["args"][1]
            self.assertNotIn("carried", first)
            self.assertEqual(first["containers"], {
                "job_pouch": {"size": 4, "items": []}, "transport": {"size": 1, "items": []},
                "pickup_pet": {"size": 2, "items": [{"slot": 1, "name": "Native potion", "model": 8,
                                                      "code": "ITEM_ETC_HP_POTION_01", "quantity": 3}]},
            })
            self.assertEqual(first["job_goods"], {"pouch_units": 0, "transport_units": 0})
            regular = {}
            report = plugin.collect(me, regular, native_pets=pets)
            self.assertEqual({kind: regular[kind] for kind in first["containers"]}, first["containers"])
            self.assertEqual(report["job_goods"], first["job_goods"])
            trade_good = {"name": "Native shipment", "model": 7, "servername": "ITEM_ETC_TRADE_CH_01", "quantity": 11}
            pet_reader.return_value = {**pets, 13: pets[10], 14: {"type": "transport", "items": [native_item, trade_good]}}
            pouch.return_value = {"size": 4, "items": [native_item]}
            publisher.tick(self.config, 3)
            update = thread.call_args.kwargs["args"][1]
            self.assertEqual(update["sequence"], first["sequence"] + 1)
            self.assertEqual(update["containers"], {
                "job_pouch": None, "pickup_pet": None, "transport": None,
            })
            self.assertEqual(update["job_goods"], {"pouch_units": None, "transport_units": 11})
            report = plugin.collect(me, regular, native_pets=pet_reader.return_value)
            self.assertEqual({kind: regular[kind] for kind in update["containers"]}, update["containers"])
            self.assertEqual(report["job_goods"], {"transport_units": 11})
            pet_reader.return_value = {14: {"type": "transport", "size": 5, "items": [trade_good]}}
            publisher.tick(self.config, 4)
            self.assertEqual(thread.call_args.kwargs["args"][1]["job_goods"], {"pouch_units": None, "transport_units": None})
            self.assertNotIn("job_goods", plugin.collect(me, regular, native_pets=pet_reader.return_value))
            self.assertIsNone(regular["transport"])
            self.assertEqual(pet_reader.call_count, 4)

    def test_cargo_full_report_distinguishes_unavailable_and_empty_native_bags(self):
        plugin = self.plugin
        me = plugin.get_character_data()
        pickup = {"type": "pick", "size": 2, "items": [None, {}]}
        with patch.object(plugin.phBot, "get_job_pouch", create=True, return_value={"size": 3, "items": []}):
            containers = {}
            data = plugin.collect(me, containers, native_pets={1: pickup})
            self.assertEqual(containers["pickup_pet"], {"size": 2, "items": []})
            self.assertIsNone(containers["transport"])
            self.assertEqual(data["job_goods"], {"pouch_units": 0, "transport_units": 0})

            for pets in ({1: pickup, 2: {"type": "none"}},
                         {1: dict(pickup, items=[None])},
                         {1: dict(pickup, items=[None, {"model": 24}])},
                         {1: pickup, 2: pickup}):
                data = plugin.collect(me, containers, native_pets=pets)
                self.assertIsNone(containers["pickup_pet"])
                self.assertEqual(data["job_goods"]["pouch_units"], 0)

    def test_live_avatar_follows_native_moves_without_a_carried_inventory_read(self):
        plugin = self.plugin
        me = dict(plugin.get_character_data(), model=1907, locale=plugin.VSRO)
        plugin.get_character_data.return_value = me
        plugin.get_inventory.return_value = None
        scope = plugin.event_scope(self.config, "Legion", "Blade", me["account_id"])
        frame = scope, 50
        plugin.last_confirmed_game_frame = plugin.active_game_frame = frame
        native = plugin.character_inventory
        native.epoch = plugin.game_epoch
        native.model = me["model"]
        native.login_publisher = scope[3:]
        native.slots = {2: plugin.AvatarItem(92, "Native dress", 4, "dress", None)}
        publisher = self.scripted_measurement_publisher()
        publisher.retry_after = 30
        with patch.object(plugin.threading, "Thread") as thread, patch.object(plugin.time, "time", return_value=51) as clock:
            thread.return_value.is_alive.return_value = False
            publisher.tick(self.config, 1)
            thread.assert_not_called()
            publisher.avatar_frame = frame
            publisher.tick(self.config, 2)
            worn = thread.call_args.kwargs["args"][1]
            self.assertNotIn("carried", worn)
            self.assertEqual(worn["observed_at"], 51)
            self.assertEqual(worn["containers"]["avatar"], {"size": 5, "items": [
                {"slot": 2, "model": 92, "name": "Native dress", "quantity": 1, "plus": 4, "avatar_kind": "dress"},
            ]})

            native.capture_move(bytes((1, 0x23, 2, 15, 0, 0, 0)))
            clock.return_value = 52
            publisher.tick(self.config, 3)
            self.assertEqual(thread.call_args.kwargs["args"][1]["containers"]["avatar"], {"size": 5, "items": []})

            native.capture_move(bytes((1, 0x23, 2, 15, 0, 0, 0)))
            clock.return_value = 53
            publisher.tick(self.config, 4)
            self.assertIsNone(thread.call_args.kwargs["args"][1]["containers"]["avatar"])

            clock.return_value = 56
            plugin.active_game_frame = plugin.last_confirmed_game_frame = (scope, 55)
            thread.reset_mock()
            publisher.tick(self.config, 5)
            thread.assert_not_called()

    def test_live_pet_status_distinguishes_death_despawn_and_an_unavailable_reader(self):
        plugin = self.plugin
        me = plugin.get_character_data()
        scope = plugin.event_scope(self.config, "Legion", "Blade", me["account_id"])
        plugin.last_confirmed_game_frame = plugin.active_game_frame = (scope, 50)
        publisher = self.scripted_measurement_publisher()
        horse = {"type": "horse", "model": 831, "name": "Native horse", "servername": "COS_HORSE_TEST", "hp": 60, "hp_max": 100,
                 "mounted": False, "items": [None]}
        with patch.object(plugin.phBot, "get_pets", return_value={67001: horse}, create=True) as read, \
             patch.object(plugin.phBot, "get_monster", return_value={
                 "servername": "COS_HORSE_TEST", "name": "Yağız at", "hp": 900, "level": 10,
             }, create=True) as model_read, \
             patch.object(publisher, "publish_inventory"), patch.object(plugin.threading, "Thread") as thread:
            thread.return_value.is_alive.return_value = False
            publisher.tick(self.config, 1)
            initial = thread.call_args.kwargs["args"][1]
            self.assertEqual(initial["pets"]["rows"][0]["hp"], 60)
            self.assertEqual(initial["pets"]["rows"][0]["name"], "Native horse")
            self.assertEqual(initial["pet_model_names"], [{"model": 831, "code": "COS_HORSE_TEST", "name": "Yağız at"}])
            self.assertEqual(plugin.collect(me, {}, native_pets={67001: horse})["pet_model_names"], initial["pet_model_names"])
            self.assertFalse(initial["pets"]["rows"][0]["mounted"])
            self.assertNotIn("67001", json.dumps(initial["pets"]))
            self.assertNotIn("items", initial["pets"]["rows"][0])
            horse.update(hp=0, mounted=True)
            publisher.tick(self.config, 1.5)
            thread.assert_called_once()
            publisher.tick(self.config, 2)
            updated = thread.call_args.kwargs["args"][1]
            self.assertEqual(updated["at"], 50)
            self.assertEqual(updated["pets"]["rows"][0]["hp"], 0)
            self.assertTrue(updated["pets"]["rows"][0]["mounted"])
            read.return_value = {67003: {"type": "none"}}
            publisher.tick(self.config, 3)
            unidentified = thread.call_args.kwargs["args"][1]
            self.assertEqual(unidentified["pets"]["rows"][0]["kind"], "unknown")
            self.assertNotIn("67003", json.dumps(unidentified["pets"]))
            read.return_value = {}
            publisher.tick(self.config, 4)
            self.assertEqual(thread.call_args.kwargs["args"][1]["pets"], {"rows": []})
            self.assertNotIn("pet_model_names", thread.call_args.kwargs["args"][1])
            read.return_value = None
            publisher.tick(self.config, 5)
            self.assertEqual(thread.call_args.kwargs["args"][1]["pets"], {"rows": None})
            self.assertEqual(read.call_count, 5)
            model_read.assert_called_once_with(831)

    def test_pet_model_names_require_the_native_code_and_stay_with_the_game_scope(self):
        plugin = self.plugin
        owned = {"type": "pick", "model": 831, "servername": "COS_P_TEST"}
        models = {831: {"servername": "COS_P_TEST", "name": "Sessiz maymun"},
                  832: {"servername": "COS_OTHER", "name": "Wrong model name"},
                  833: {"servername": "COS_P_UNTRANSLATED", "name": "COS_P_UNTRANSLATED"}}
        reading = plugin.pet_observations({
            1: owned, 2: owned, 3: dict(owned, model=832), 4: dict(owned, servername=None),
            5: dict(owned, model=833, servername="COS_P_UNTRANSLATED"),
        })
        with patch.object(plugin.phBot, "get_monster", create=True, side_effect=models.get):
            expected = [{"model": 831, "code": "COS_P_TEST", "name": "Sessiz maymun"}]
            self.assertEqual(plugin.pet_model_names(reading, "Legion", 22), expected)
            self.assertTrue(all(row["name"] is None for row in reading))
            models[831]["name"] = "Native monkey"
            self.assertEqual(plugin.pet_model_names(reading, "Legion", 22), expected)
            self.assertEqual(plugin.pet_model_names(reading, "Legion", 56)[0]["name"], "Native monkey")
            models[831]["name"] = "Other realm monkey"
            self.assertEqual(plugin.pet_model_names(reading, "Another server", 56)[0]["name"], "Other realm monkey")

    def test_live_guild_only_transmits_changes_or_renewals_after_capability_negotiation(self):
        plugin = self.plugin
        me = dict(plugin.get_character_data(), locale=plugin.VSRO, guild="Native Guild")
        plugin.get_character_data.return_value = me
        scope = plugin.event_scope(self.config, "Legion", "Blade", me["account_id"])
        confirmed = (scope, 50)
        plugin.last_confirmed_game_frame = plugin.active_game_frame = confirmed
        publisher = self.scripted_measurement_publisher()
        member = {"name": "Scout", "online": 0, "region": 25000, "authority": 0, "model": 1907}
        roster = {986101: {"name": "Blade", "online": 1, "authority": 1}, 986102: member}
        unions = {5310: {"name": "Native Guild", "count": 2, "master": "Blade"}}
        with patch.object(plugin.phBot, "get_guild", create=True, return_value=roster) as source, \
             patch.object(plugin.phBot, "get_guild_union", create=True, return_value=unions) as union, \
             patch.object(publisher, "publish_inventory"), patch.object(plugin.threading, "Thread") as thread:
            thread.return_value.is_alive.return_value = False
            publisher.tick(self.config, 1)
            source.assert_not_called()
            self.assertNotIn("guild", thread.call_args.kwargs["args"][1])
            publisher.guild_frame = confirmed
            publisher.guild_name = "Native Guild"
            publisher.tick(self.config, 1.5)
            initial = thread.call_args.kwargs["args"][1]["guild"]
            self.assertEqual(initial["name"], "Native Guild")
            self.assertFalse(initial["observations"]["guild"][1]["online"])
            self.assertIsNone(initial["observations"]["guild"][1]["region"])
            self.assertEqual(initial["observations"]["guild_union"][0]["count"], 2)
            self.assertNotIn("986102", json.dumps(initial))
            self.assertNotIn("model", initial["observations"]["guild"][1])

            me["hp"] -= 1
            member.update(online=1)
            publisher.tick(self.config, 2)
            self.assertNotIn("guild", thread.call_args.kwargs["args"][1])
            source.assert_called_once()
            publisher.tick(self.config, 3.5)
            updated = thread.call_args.kwargs["args"][1]
            self.assertEqual(updated["at"], 50)
            self.assertEqual(updated["guild"]["observations"]["guild"][1]["zone"], "Zone")
            sent = thread.call_count
            publisher.tick(self.config, 5.5)
            self.assertEqual(thread.call_count, sent)
            publisher.tick(self.config, 6.5)
            self.assertEqual(thread.call_args.kwargs["args"][1]["guild"], updated["guild"])

            source.return_value = {986102: member}
            union.return_value = {}
            publisher.tick(self.config, 7.5)
            observations = thread.call_args.kwargs["args"][1]["guild"]["observations"]
            self.assertIsNone(observations["guild"])
            self.assertEqual(observations["guild_union"], [])
            native_reads = source.call_count
            me["guild"] = "Other Guild"
            publisher.tick(self.config, 8)
            self.assertEqual(thread.call_args.kwargs["args"][1]["guild"], {"name": "Other Guild"})
            me["guild"] = ""
            publisher.tick(self.config, 8.5)
            self.assertEqual(source.call_count, native_reads)
            self.assertEqual(thread.call_args.kwargs["args"][1]["guild"], {"name": None})

            departed = (scope, 51)
            publisher.guild_frame = plugin.last_confirmed_game_frame = plugin.active_game_frame = departed
            publisher.guild_name = None
            publisher.tick(self.config, 9)
            final = thread.call_args.kwargs["args"][1]["guild"]
            self.assertIsNone(final["name"])
            self.assertEqual(final["observations"]["guild"], [])
            self.assertEqual(final["observations"]["guild_union"], [])
            self.assertEqual(source.call_count, native_reads)

    def test_live_academy_qualifies_membership_and_notice_before_publishing_changes(self):
        plugin = self.plugin
        me = dict(plugin.get_character_data(), locale=plugin.VSRO)
        plugin.get_character_data.return_value = me
        scope = plugin.event_scope(self.config, "Legion", "Blade", me["account_id"])
        confirmed = (scope, 50)
        plugin.last_confirmed_game_frame = plugin.active_game_frame = confirmed
        publisher = self.scripted_measurement_publisher()
        scout = {"name": "Scout", "online": 1, "type": 2, "x": 1234, "y": 5678}
        members = {"id": 237, 986101: {"name": "Blade", "online": 1, "type": 0}, 986102: scout}
        plugin.academy_notice.record = (237, {"title": "First notice", "body": "Meet at the gate"})
        with patch.object(plugin.phBot, "get_academy", create=True, return_value=members) as source, \
             patch.object(publisher, "publish_inventory"), patch.object(plugin.threading, "Thread") as thread:
            thread.return_value.is_alive.return_value = False
            publisher.tick(self.config, 1)
            source.assert_not_called()
            self.assertNotIn("academy", thread.call_args.kwargs["args"][1])
            publisher.academy_frame = confirmed
            publisher.tick(self.config, 2)
            initial = thread.call_args.kwargs["args"][1]["academy"]
            self.assertEqual(initial["academy_notice"]["title"], "First notice")
            self.assertTrue(initial["academy"][1]["online"])
            self.assertEqual(initial["game_locale"], 22)
            self.assertNotIn("986102", json.dumps(initial))
            self.assertNotIn("id", initial)
            self.assertNotIn("x", initial["academy"][1])

            me["hp"] -= 1
            scout.update(online=0)
            plugin.academy_notice.record = (237, {"title": "Résumé", "body": "Today\nOutside"})
            publisher.tick(self.config, 2.5)
            self.assertNotIn("academy", thread.call_args.kwargs["args"][1])
            publisher.tick(self.config, 3)
            changed = thread.call_args.kwargs["args"][1]
            self.assertEqual(changed["at"], 50)
            self.assertFalse(changed["academy"]["academy"][1]["online"])
            self.assertEqual(changed["academy"]["academy_notice"]["body"], "Today\nOutside")

            source.return_value = None
            publisher.tick(self.config, 4)
            self.assertEqual(thread.call_args.kwargs["args"][1]["academy"], {"academy": None, "game_locale": 22})
            source.return_value = {}
            publisher.tick(self.config, 5)
            self.assertEqual(thread.call_args.kwargs["args"][1]["academy"], {"academy": [], "game_locale": 22})
            source.return_value = {"id": 238, 986101: members[986101]}
            publisher.tick(self.config, 6)
            self.assertNotIn("academy_notice", thread.call_args.kwargs["args"][1]["academy"])
            self.assertIsNone(plugin.academy_notice.record)
            source.return_value = {"id": 238, 986102: scout}
            publisher.tick(self.config, 7)
            self.assertEqual(thread.call_args.kwargs["args"][1]["academy"], {"academy": None, "game_locale": 22})

    def test_live_quests_send_native_changes_without_requiring_a_new_report(self):
        plugin = self.plugin
        me = plugin.get_character_data()
        scope = plugin.event_scope(self.config, "Legion", "Blade", me["account_id"])
        confirmed = (scope, 50)
        plugin.last_confirmed_game_frame = plugin.active_game_frame = confirmed
        publisher = self.scripted_measurement_publisher()
        quest = {"name": "Native quest", "servername": "Q_LIVE", "npc": [2914],
                 "objectives_completed": False, "completed": False,
                 "objectives": [{"id": 0, "servername": "Q_STEP_1", "notice": "Collect a quest item",
                                 "progress": 0, "completed": False}]}
        with patch.object(plugin.phBot, "get_quests", create=True, return_value={22: quest}) as source, \
             patch.object(plugin.phBot, "get_npcs", create=True, return_value={9: {"model": 2914, "name": "Native NPC"}}) as nearby, \
             patch.object(plugin.phBot, "get_monster", create=True, return_value={"servername": "NPC_FIXTURE", "name": "Native NPC"}) as models, \
             patch.object(publisher, "publish_inventory"), patch.object(plugin.threading, "Thread") as thread:
            thread.return_value.is_alive.return_value = False
            publisher.tick(self.config, 1)
            source.assert_not_called()
            self.assertNotIn("quests", thread.call_args.kwargs["args"][1])
            publisher.quests_frame = confirmed
            publisher.tick(self.config, 2)
            self.assertEqual(thread.call_args.kwargs["args"][1]["quests"]["rows"], [
                {"id": 22, "name": "Native quest", "code": "Q_LIVE", "npcs": [{"model": 2914, "name": "Native NPC"}],
                 "objectives_completed": False, "completed": False},
            ])
            models.assert_not_called()
            nearby.return_value = {}
            quest["objectives_completed"] = True
            publisher.quest_objectives_frame = confirmed
            publisher.tick(self.config, 3)
            changed = thread.call_args.kwargs["args"][1]
            self.assertEqual(changed["at"], 50)
            self.assertTrue(changed["quests"]["rows"][0]["objectives_completed"])
            self.assertEqual(changed["quests"]["rows"][0]["npcs"], [{"model": 2914, "name": "Native NPC"}])
            self.assertEqual(changed["quests"]["rows"][0]["objectives"], [
                {"id": 0, "code": "Q_STEP_1", "notice": "Collect a quest item", "progress": 0, "completed": False},
            ])
            models.assert_called_once_with(2914)
            source.return_value = {}
            publisher.tick(self.config, 4)
            self.assertEqual(thread.call_args.kwargs["args"][1]["quests"], {"rows": []})
            source.return_value = None
            publisher.tick(self.config, 5)
            self.assertEqual(thread.call_args.kwargs["args"][1]["quests"], {"rows": None})
            me["hp"] -= 1
            publisher.tick(self.config, 6)
            self.assertNotIn("quests", thread.call_args.kwargs["args"][1])
            publisher.tick(self.config, 8)
            self.assertEqual(thread.call_args.kwargs["args"][1]["quests"], {"rows": None})

    def test_quest_objectives_keep_native_order_and_distinguish_empty_and_unavailable(self):
        read = self.plugin.quest_objectives
        self.assertIsNone(read(None))
        self.assertEqual(read([]), [])
        self.assertEqual(read([{"id": 4, "progress": -1}, {"id": 0, "progress": 7, "completed": True}]), [
            {"id": 4, "code": None, "notice": None, "progress": None, "completed": None},
            {"id": 0, "code": None, "notice": None, "progress": 7, "completed": True},
        ])
        self.assertIsNone(read([{"id": 0}, {"id": 0}]))

    def test_over_budget_quest_objectives_leave_the_base_rows_readable(self):
        core = {"server": "Legion", "name": "Blade", "at": 50, "values": {"hp": 0}}
        base = {"id": 22, "name": "Native quest", "npcs": []}
        objectives = [{"id": idx, "notice": "標" * 300} for idx in range(16)]
        quests = {"rows": [dict(base, id=quest_id, objectives=objectives) for quest_id in (1, 2, 3)]}
        client = MagicMock()
        client.open.return_value.__enter__.return_value.status = 204
        with patch.object(self.plugin, "publisher_client", return_value=client):
            self.plugin.post(self.config, dict(core, quests=quests), "telemetry/live")
        sent = json.loads(client.open.call_args.args[0].data)
        self.assertEqual(sent, dict(core, quests={"rows": [dict(base, id=idx) for idx in (1, 2, 3)]}))

    def test_quest_target_names_are_resolved_per_native_model_and_server(self):
        plugin = self.plugin
        quests = {22: {"name": "Fixture quest", "npc": [31, 32, 33, 34, 34]},
                  23: {"name": "Second quest", "npc": [32]}}
        nearby = {32: {"model": 31, "name": "Visible NPC"},
                  400: {"model": 33, "name": "Ambiguous first"}, 500: {"model": 33, "name": "Ambiguous second"}}
        rows = {31: {"servername": "NPC_FIXTURE_31", "name": "Catalog NPC"},
                32: {"servername": "NPC_FIXTURE_32", "name": "Distant NPC"},
                33: {"servername": "NPC_FIXTURE_33", "name": "Qualified NPC"},
                34: {"name": "Unqualified NPC"}}
        with patch.object(plugin.phBot, "get_monster", create=True, side_effect=rows.get) as models:
            reading = plugin.quest_observations(quests, nearby, "Legion")
            self.assertEqual(reading[0]["npcs"], [
                {"model": 31, "name": "Visible NPC"}, {"model": 32, "name": "Distant NPC"},
                {"model": 33, "name": "Qualified NPC"}, {"model": 34, "name": None},
            ])
            self.assertEqual(reading[1]["npcs"], [{"model": 32, "name": "Distant NPC"}])
            self.assertEqual([entry.args[0] for entry in models.call_args_list], [32, 33, 34])
            rows[32]["name"] = "Different server NPC"
            self.assertEqual(plugin.quest_observations(quests, nearby, "Legion"), reading)
            self.assertEqual(plugin.quest_observations(quests, nearby, "Other")[1]["npcs"],
                             [{"model": 32, "name": "Different server NPC"}])
            plugin.game_epoch += 1
            rows[32]["name"] = "Next login NPC"
            self.assertEqual(plugin.quest_observations(quests, nearby, "Legion")[1]["npcs"],
                             [{"model": 32, "name": "Next login NPC"}])

    def test_live_town_shops_sends_merchant_changes_and_distinguishes_unavailable(self):
        plugin = self.plugin
        me = plugin.get_character_data()
        scope = plugin.event_scope(self.config, "Legion", "Blade", me["account_id"])
        confirmed = (scope, 50)
        plugin.last_confirmed_game_frame = plugin.active_game_frame = confirmed
        publisher = self.scripted_measurement_publisher()
        merchant = {9: {"model": 20, "name": "Herbalist", "region": 12, "x": 21, "y": 29}}
        stock = {0: {2: {"model": 132, "name": "Potion"}}, 1: {3: {"model": 132, "name": "Potion"}}}
        with patch.object(plugin, "native_position", return_value=(12, 20, 30, 0)) as position, \
             patch.object(plugin.phBot, "get_npcs", create=True, return_value=merchant) as npcs, \
             patch.object(plugin.phBot, "get_npc_goods", create=True, return_value=stock) as goods, \
             patch.object(publisher, "publish_inventory"), patch.object(plugin.threading, "Thread") as thread:
            thread.return_value.is_alive.return_value = False
            publisher.tick(self.config, 1)
            self.assertNotIn("town_shops", thread.call_args.kwargs["args"][1])
            goods.assert_not_called()
            publisher.town_shops_frame = confirmed
            publisher.tick(self.config, 2)
            shops = thread.call_args.kwargs["args"][1]["town_shops"]["rows"]["shops"]
            self.assertEqual(shops[0]["items"], [{"page": 0, "slot": 2, "model": 132, "name": "Potion"},
                                                {"page": 1, "slot": 3, "model": 132, "name": "Potion"}])
            position.return_value = (13, 20, 30, 0)
            publisher.tick(self.config, 3)
            self.assertEqual(thread.call_args.kwargs["args"][1]["town_shops"], {"rows": {"shops": [], "limited": False}})
            npcs.return_value = None
            publisher.tick(self.config, 4)
            self.assertEqual(thread.call_args.kwargs["args"][1]["town_shops"], {"rows": None})
            position.return_value = (12, 20, 30, 0)
            npcs.return_value = merchant
            goods.side_effect = ValueError("Reader unavailable")
            publisher.tick(self.config, 5)
            self.assertEqual(thread.call_args.kwargs["args"][1]["town_shops"], {"rows": None})

    def test_live_town_shop_clipping_keeps_a_valid_ordered_prefix(self):
        items = [{"page": 0, "slot": slot, "model": 132, "name": "Potion"} for slot in (2, 3, 4)]
        shop = {"model": 9, "name": "Herbalist", "items": items}
        core = {"sequence": 3}
        full = {"rows": {"shops": [shop], "limited": False}}
        prefix = {"rows": {"shops": [dict(shop, items=items[:2])], "limited": True}}
        budget = len(self.plugin.payload_bytes(dict(core, town_shops=prefix)))
        self.assertEqual(self.plugin.fit_live_town_shops(core, full, budget), prefix)
        self.assertEqual(len(full["rows"]["shops"][0]["items"]), 3)

    def test_live_players_sends_native_gear_changes_with_current_report_scope(self):
        plugin = self.plugin
        me = plugin.get_character_data()
        scope = plugin.event_scope(self.config, "Legion", "Blade", me["account_id"])
        confirmed = (scope, 50)
        plugin.last_confirmed_game_frame = plugin.active_game_frame = confirmed
        publisher = self.scripted_measurement_publisher()
        player = {"name": "Scout", "guild": "Native guild", "x": 4, "y": 5, "region": 12,
                  "items": [{"model": 1203, "name": "Native blade", "plus": 0}]}
        with patch.object(plugin.phBot, "get_players", create=True, return_value={98: player}) as native, \
             patch.object(plugin, "nearby_spawns") as spawns, patch.object(publisher, "publish_inventory"), \
             patch.object(plugin.threading, "Thread") as thread:
            thread.return_value.is_alive.return_value = False
            publisher.tick(self.config, 1)
            self.assertNotIn("players", thread.call_args.kwargs["args"][1])
            publisher.players_frame = confirmed
            native.reset_mock()
            publisher.tick(self.config, 2)
            native.assert_called_once_with()
            body = thread.call_args.kwargs["args"][1]
            row = body["players"]["players"]["rows"][0]
            self.assertEqual(row["gear"], [{"model": 1203, "name": "Native blade", "plus": 0, "level": None, "degree": None}])
            self.assertNotIn("id", row)
            player["items"][0]["plus"] = 5
            publisher.tick(self.config, 3)
            changed = thread.call_args.kwargs["args"][1]
            self.assertEqual(body["at"], changed["at"])
            self.assertEqual(changed["players"]["players"]["rows"][0]["gear"][0]["plus"], 5)

            native.return_value = None
            spawns.snapshot.return_value = {}
            publisher.tick(self.config, 4)
            self.assertEqual(thread.call_args.kwargs["args"][1]["players"], {"players": {"source": "spawns", "rows": []}})
            spawns.snapshot.assert_called_once()
            self.assertFalse(spawns.snapshot.call_args.kwargs["positions_only"])
            spawns.snapshot.return_value = None
            plugin.get_party.return_value = None
            publisher.tick(self.config, 5)
            self.assertEqual(thread.call_args.kwargs["args"][1]["players"], {"players": None})
            me["hp"] -= 1
            publisher.tick(self.config, 6)
            self.assertNotIn("players", thread.call_args.kwargs["args"][1])
            publisher.tick(self.config, 8)
            self.assertEqual(thread.call_args.kwargs["args"][1]["players"], {"players": None})

    def test_enrollment_defaults_publish_native_data_and_allow_supported_settings(self):
        blade = self.plugin.get_character_data()
        bard = {**blade, "name": "Bard"}
        self.assertTrue(self.plugin.reports_character(self.config, blade, "radar_characters"))
        self.assertFalse(self.plugin.reports_character(self.config, bard, "radar_characters"))
        self.assertFalse(self.plugin.reports_character({**self.config, "radar_characters": []}, blade, "radar_characters"))
        read_only = {**self.config, "read_only_characters": [{"server": "Legion", "name": "Blade"}]}
        self.assertFalse(self.plugin.command_enabled(read_only, blade))
        self.assertEqual(self.plugin.pick_rule_access(read_only, blade), "read_only")
        self.assertTrue(self.plugin.reports_character(read_only, blade, "radar_characters"))
        self.assertEqual(self.plugin.pick_rule_access({**self.config, "gameplay_writes": False}, blade), "read_only")
        with patch.object(self.plugin.phBot, "set_profile", create=True):
            self.assertTrue(self.plugin.setting_enabled(self.config, blade, "protection", "set_profile"))
            self.assertFalse(self.plugin.setting_enabled(read_only, blade, "protection", "set_profile"))
            listed = {**self.config, "command_characters": [{"server": "Legion", "name": "Blade"}]}
            self.assertFalse(self.plugin.setting_enabled(listed, blade, "protection", "set_profile"))
        with patch.object(self.plugin.phBot, "sort_inventory", create=True), \
             patch.object(self.plugin.phBot, "move_to", create=True):
            self.assertTrue(self.plugin.action_enabled(self.config, blade, "sort_inventory"))
            self.assertFalse(self.plugin.action_enabled(self.config, bard, "sort_inventory"))
            self.assertFalse(self.plugin.action_enabled(read_only, blade, "sort_inventory"))
            self.assertFalse(self.plugin.action_enabled(listed, blade, "sort_inventory"))
            self.assertTrue(self.plugin.action_enabled(self.config, blade, "walk_to"))
            self.assertFalse(self.plugin.action_enabled(read_only, blade, "walk_to"))
            self.assertFalse(self.plugin.action_enabled(listed, blade, "walk_to"))
        self.assertFalse(self.plugin.party_loot_enabled(self.config, blade, self.plugin.VSRO))
        self.assertIsNone(self.plugin.chat_entry(self.config, blade))

    def test_native_catalog_discovery_uses_the_exact_local_server_file(self):
        config_dir = self.root / "Config"
        config_dir.mkdir()
        data_dir = self.root / "Data"
        data_dir.mkdir()
        catalog = data_dir / "Legion.db3"
        catalog.touch()
        mapped = data_dir / "Locale.db3"
        mapped.touch()
        with patch.object(self.plugin, "CONFIG", config_dir / "Sroster.json"):
            self.assertEqual(self.plugin.native_catalog_path(self.config, "quest_catalogs", "Legion"), catalog.resolve())
            self.assertIsNone(self.plugin.native_catalog_path(self.config, "quest_catalogs", "../Legion"))
            self.assertIsNone(self.plugin.native_catalog_path({**self.config, "quest_catalogs": {}}, "quest_catalogs", "Legion"))
            override = {**self.config, "quest_catalogs": {"Legion": mapped.name}}
            self.assertEqual(self.plugin.native_catalog_path(override, "quest_catalogs", "Legion"), mapped.resolve())

    def test_stall_inventory_reports_only_confirmed_empty_profile_maps(self):
        self.plugin.get_profile.return_value = "Hunt"
        path = self.root / "Legion_Blade.Hunt.json"
        report = self.plugin.collect(self.plugin.get_character_data())
        for native, expected in [
            ({"Items": {}, "Consignment": {}}, ["items", "consignment"]),
            ({"Items": {"local-item-fixture": 101}, "Consignment": {}}, ["consignment"]),
            ({"Items": [], "Consignment": None}, None),
        ]:
            path.write_text(json.dumps({"Stall": native}))
            with patch.object(self.plugin, "post") as send:
                self.plugin.publish(self.config, report, {}, protection=(str(path), path.name))
                main = next(call.args[1] for call in send.call_args_list if len(call.args) < 3 or call.args[2] == "report")
            self.assertEqual(main.get("stall_empty_item_maps"), expected)
            self.assertNotIn("local-item-fixture", json.dumps(main))

    def test_bag_codes_are_optional_under_the_main_report_size_limit(self):
        report = self.plugin.collect(self.plugin.get_character_data())
        report["inventory"] = [dict(slot=slot, name="N" * 110, quantity=9, plus=2, durability=101, model=8,
                                    code="ITEM_" + "N" * 115) for slot in range(13, 256)]
        self.assertGreater(len(self.plugin.payload_bytes(report)), 65536)
        opener = MagicMock()
        opener.open.return_value.__enter__.return_value.status = 204
        with patch.object(self.plugin.request, "build_opener", return_value=opener):
            self.plugin.post(self.config, report)
        body = opener.open.call_args.args[0].data
        self.assertLessEqual(len(body), 65536)
        projected = json.loads(body)["inventory"]
        self.assertEqual(len(projected), 243)
        self.assertEqual(projected[0], {key: value for key, value in report["inventory"][0].items() if key != "code"})
        self.assertNotIn("code", projected[-1])

    def test_report_size_keeps_inventory_and_activity_when_base_stats_do_not_fit(self):
        report = self.plugin.collect(self.plugin.get_character_data())
        bounds = {name: [2616, 3178] for name, *_ in self.plugin.WEAPON_BASE_STATS}
        facts = {"rare": True, "level": 114, "base_stats": bounds}
        report["activity"] = {"quests": {"active": []}}
        report["inventory"] = [dict(slot=slot, name="Gear fixture", model=4085, plus=7, facts=facts)
                               for slot in range(13, 256)]
        self.assertGreater(len(self.plugin.payload_bytes(report)), 65536)
        opener = MagicMock()
        opener.open.return_value.__enter__.return_value.status = 204
        with patch.object(self.plugin.request, "build_opener", return_value=opener):
            self.plugin.post(self.config, report)
        body = opener.open.call_args.args[0].data
        self.assertLessEqual(len(body), 65536)
        sent = json.loads(body)
        self.assertEqual(sent["activity"], report["activity"])
        self.assertEqual(sent["inventory"], [dict(row, facts={"rare": True, "level": 114}) for row in report["inventory"]])
        self.assertIn("base_stats", report["inventory"][0]["facts"])

    def test_report_size_keeps_generic_rarity_when_seal_grades_do_not_fit(self):
        report = self.plugin.collect(self.plugin.get_character_data())
        facts = {"rare": True, "seal_grade": "星" * 48, "degree": 12, "requirements": {
            "race": "chinese", "level": 111, "masteries": [{"id": 257, "name": "Bicheon", "level": 111}],
        }}
        report["inventory"] = [dict(slot=slot, name="N" * 110, quantity=1, model=4085, facts=facts)
                               for slot in range(13, 256)]
        self.assertGreater(len(self.plugin.payload_bytes(report)), 65536)
        opener = MagicMock()
        opener.open.return_value.__enter__.return_value.status = 204
        with patch.object(self.plugin.request, "build_opener", return_value=opener):
            self.plugin.post(self.config, report)
        body = opener.open.call_args.args[0].data
        self.assertLessEqual(len(body), 65536)
        self.assertEqual(json.loads(body)["inventory"], [dict(row, facts={"rare": True}) for row in report["inventory"]])
        self.assertIn("seal_grade", report["inventory"][0]["facts"])
        self.assertIn("requirements", report["inventory"][0]["facts"])

    def test_large_inventory_transmissions_preserve_blue_counts_when_labels_do_not_fit(self):
        labels = [{"id": i, "label": "増" * 120} for i in range(1, 33)]
        source = {"family": 6, "variance": 31, "blue_options": 32, "blue_attributes": labels}
        rows = [dict(slot=slot, name="Gear", model=3, plus=7, quantity=1, roll_source=source)
                for slot in range(13, 133)]
        pack = {"size": 133, "items": rows}
        cases = (
            ("report", 65536, {"inventory": rows}, lambda body: body["inventory"]),
            ("telemetry/inventory", 262144, {"carried": pack, "equipment": {"size": 13, "items": []}},
             lambda body: body["carried"]["items"]),
            ("containers", 1_048_576, {"containers": {"storage": pack}},
             lambda body: body["containers"]["storage"]["items"]),
        )
        opener = MagicMock()
        opener.open.return_value.__enter__.return_value.status = 204
        with patch.object(self.plugin.request, "build_opener", return_value=opener):
            for route, limit, data, read_items in cases:
                with self.subTest(route=route):
                    self.assertGreater(len(self.plugin.payload_bytes(data)), limit)
                    self.plugin.post(self.config, data, route)
                    body = opener.open.call_args.args[0].data
                    self.assertLessEqual(len(body), limit)
                    saved = read_items(json.loads(body))
                    self.assertEqual(len(saved), len(rows))
                    self.assertEqual(saved[0]["roll_source"], {"family": 6, "variance": 31, "blue_options": 32})
                    self.assertEqual(rows[0]["roll_source"]["blue_attributes"], labels)

    def test_explicit_publisher_network_is_used_for_reports_and_auxiliary_requests(self):
        source = self.plugin.network_source(19, "192.0.2.10")
        self.assertIsNone(self.plugin.read_network_source())
        self.plugin.replace_json(self.plugin.network_preferences_path(), source._asdict())
        self.assertEqual(self.plugin.read_network_source(), source)
        client = MagicMock()
        client.open.return_value.__enter__.return_value.status = 204
        with patch.object(self.plugin.request, "build_opener", return_value=client) as build:
            for route in ("report", "containers", "commands/next", "commands/id/authorize", "chat/send/next"):
                self.plugin.post(self.config, {"name":"Blade"}, route)
                proxy, redirect, handler = build.call_args.args
                self.assertEqual(proxy.proxies, {})
                self.assertIsNone(redirect.redirect_request(None, None, 302, "", {}, "https://other.example"))
                self.assertEqual(handler.source, source)
                self.assertTrue(handler._context.check_hostname)
                self.assertEqual(handler._context.verify_mode, self.plugin.ssl.CERT_REQUIRED)
                self.assertNotIn(source.address, client.open.call_args.args[0].data.decode())
            with patch.object(handler, "do_open") as dispatch:
                handler.https_open(client.open.call_args.args[0])
                make_connection, _ = dispatch.call_args.args
                with patch.object(self.plugin, "connect_from_source") as connect:
                    connection = make_connection("sroster.example", timeout=8, **dispatch.call_args.kwargs)
                    self.assertIs(connection._context, handler._context)
                    connection._create_connection(("sroster.example", 443), 8)
                    connect.assert_called_once_with(source, ("sroster.example", 443), 8)
            client.open.side_effect = self.plugin.error.URLError(self.plugin.PublisherNetworkUnavailable())
            self.plugin.send(self.config, {"name":"Blade"})
            self.assertEqual(self.plugin.outcome, self.plugin.NETWORK_PAUSED)
            self.assertEqual(build.call_count, 6)

        self.plugin.replace_json(self.plugin.network_preferences_path(), {
            "interface":0, "address":"192.0.2.10",
        })
        with patch.object(self.plugin.request, "build_opener") as build:
            self.plugin.send(self.config, {"name":"Blade"})
            self.assertEqual(self.plugin.outcome, "ValueError")
            build.assert_not_called()
        self.plugin.replace_json(self.plugin.network_preferences_path(), None)
        self.assertIsNone(self.plugin.read_network_source())

    def test_socket_uses_selected_interface_and_keeps_binding_after_connect_failure(self):
        v4 = self.plugin.network_source(7, "192.0.2.10")
        v6 = self.plugin.network_source(21, "fe80::123")
        for source, family, level, remote, bound, order in (
            (v4, socket.AF_INET, socket.IPPROTO_IP, ("198.51.100.9", 443), ("192.0.2.10", 0), "big"),
            (v6, socket.AF_INET6, socket.IPPROTO_IPV6, ("fe80::9", 443, 0, 21),
             ("fe80::123", 0, 0, 21), self.plugin.sys.byteorder),
        ):
            first, second = MagicMock(), MagicMock()
            first.connect.side_effect = OSError("fixture")
            target = ("sroster.example", 443)
            records = [(family, socket.SOCK_STREAM, socket.IPPROTO_TCP, "", remote)] * 2
            with patch.object(self.plugin.sys, "platform", "win32"), \
                 patch.object(socket, "getaddrinfo", return_value=records) as resolve, \
                 patch.object(socket, "socket", side_effect=[first, second]):
                self.assertIs(self.plugin.connect_from_source(source, target, 8), second)
                resolve.assert_called_once_with(*target, family, socket.SOCK_STREAM, socket.IPPROTO_TCP)
                for connection in (first, second):
                    connection.setsockopt.assert_called_once_with(level, 31, source.interface.to_bytes(4, order))
                    connection.bind.assert_called_once_with(bound)
                    connection.connect.assert_called_once_with(remote)
                first.close.assert_called_once_with()
                second.close.assert_not_called()

        missing = MagicMock()
        missing.bind.side_effect = OSError("fixture")
        with patch.object(self.plugin.sys, "platform", "win32"), \
             patch.object(socket, "getaddrinfo", return_value=[
                 (socket.AF_INET, socket.SOCK_STREAM, socket.IPPROTO_TCP, "", ("198.51.100.9", 443))
             ]), patch.object(socket, "socket", return_value=missing) as create:
            with self.assertRaises(self.plugin.PublisherNetworkUnavailable):
                self.plugin.connect_from_source(v4, ("sroster.example", 443), 8)
            create.assert_called_once()
            missing.connect.assert_not_called()
            missing.close.assert_called_once_with()

    def test_network_selector_saves_one_local_choice_without_editing_installation_config(self):
        raw = json.dumps([
            {"InterfaceIndex":42,"InterfaceAlias":"USB network","IPAddress":"192.0.2.10"},
            {"InterfaceIndex":9,"InterfaceAlias":"Ethernet","IPAddress":"fe80::1%9"},
            {"InterfaceIndex":0,"InterfaceAlias":"Unbound","IPAddress":"0.0.0.0"},
            {"InterfaceIndex":21,"InterfaceAlias":"Invalid","IPAddress":"example.org"},
        ])
        interfaces = self.plugin.parse_network_choices(raw)
        ethernet, modem = interfaces
        self.assertEqual(ethernet.address, "fe80::1")
        self.assertEqual(ethernet.interface, 9)
        self.assertEqual(modem.interface, 42)
        prior = self.plugin.CONFIG.read_bytes()

        qt = MagicMock()
        with patch.object(self.plugin, "QtBind", qt):
            panel = self.plugin.NetworkPanel("instance A")
            self.assertEqual(panel.choices, [None])
            panel.result.put(interfaces)
            panel.update()
            self.assertEqual(panel.choices, [None, ethernet, modem])
            qt.currentIndex.return_value = 2
            panel.save()
            self.assertEqual(self.plugin.read_network_source(), modem)

            other = self.plugin.NetworkPanel("instance B")
            self.assertEqual(other.choices, [modem, None])
            other.result.put({ethernet: interfaces[ethernet]})
            other.update()
            self.assertEqual(other.choices, [modem, None, ethernet])
            self.assertEqual(self.plugin.read_network_source(), modem)
            qt.currentIndex.return_value = 1
            other.save()
            self.assertIsNone(self.plugin.read_network_source())
        self.assertEqual(self.plugin.CONFIG.read_bytes(), prior)

    def test_network_panel_and_logs_support_the_five_publisher_languages(self):
        from string import Formatter

        plugin = self.plugin
        self.assertEqual(plugin.PUBLISHER_LANGUAGES, ("en", "tr", "de", "es", "pt-BR"))
        for key, messages in plugin.PUBLISHER_COPY.items():
            self.assertEqual(len(messages), len(plugin.PUBLISHER_LANGUAGES), key)
            source_fields = {name for _, name, _, _ in Formatter().parse(messages[0]) if name}
            for message in messages:
                self.assertTrue(message.strip(), key)
                self.assertEqual({name for _, name, _, _ in Formatter().parse(message) if name}, source_fields, key)
        for requested, expected in (("TR", "tr"), ("pt_br", "pt-BR"), ("fr", "en"), (None, "en")):
            with patch.object(plugin, "read_config", return_value={"interface_language": requested}):
                self.assertEqual(plugin.read_publisher_locale(), expected)
        with patch.object(plugin, "read_config", side_effect=ValueError):
            self.assertEqual(plugin.read_publisher_locale(), "en")

        report = json.dumps([
            {"InterfaceIndex": 7, "IPAddress": "192.0.2.7"},
            {"InterfaceIndex": 8, "InterfaceAlias": "Native {adapter}", "IPAddress": "192.0.2.8"},
        ])
        discovered = plugin.parse_network_choices(report, "de")
        self.assertEqual(discovered[plugin.network_source(7, "192.0.2.7")], "Schnittstelle 7 · 192.0.2.7")
        self.assertEqual(discovered[plugin.network_source(8, "192.0.2.8")], "Native {adapter} · 192.0.2.8")
        qt = MagicMock()
        with patch.object(plugin, "QtBind", qt), patch.object(plugin, "outcome", plugin.NETWORK_PAUSED):
            panel = plugin.NetworkPanel("fixture", "de")
            qt.createButton.assert_any_call("fixture", "sroster_save_network", "Netzwerk speichern", 196, 48)
            panel.update()
            qt.setText.assert_called_with("fixture", panel.report, plugin.publisher_text("paused", "de"))
        self.assertEqual(plugin.publisher_text("report_diagnostic", "es", code="HTTP 503"),
                         "Informe no disponible (HTTP 503)")

    def test_standard_plugin_panel_shows_connection_state_without_controls(self):
        plugin = self.plugin
        qt = MagicMock()
        with patch.object(plugin, "QtBind", qt), patch.object(plugin, "outcome", "sent"):
            panel = plugin.NetworkPanel("fixture", controls=False)
            panel.refresh()
            panel.save()
            panel.update()
        qt.createCombobox.assert_not_called()
        qt.createButton.assert_not_called()
        qt.createLabel.assert_called_once_with("fixture", "Waiting to connect.", 12, 16)
        qt.setText.assert_called_once_with("fixture", panel.report, "Live.")

    def test_native_experience_ratio_preserves_zero_and_omits_invalid_values(self):
        me = self.plugin.get_character_data.return_value
        for ratio in (0, 0.5, 1):
            self.assertEqual(self.plugin.collect(dict(me, exp_ratio=ratio))["exp_ratio"], ratio)
        for ratio in (True, -1, 101, float("nan"), "0.5", None):
            self.assertNotIn("exp_ratio", self.plugin.collect(dict(me, exp_ratio=ratio)))

    def test_game_locale_uses_a_native_byte_with_a_documented_fallback(self):
        me = self.plugin.get_character_data.return_value
        with patch.object(self.plugin.phBot, "get_locale", create=True, return_value=22) as get_locale:
            self.assertEqual(self.plugin.collect(dict(me, locale=18))["game_locale"], 18)
            self.assertEqual(self.plugin.collect(dict(me, locale=True))["game_locale"], 22)
            get_locale.return_value = 256
            self.assertNotIn("game_locale", self.plugin.collect(dict(me, locale=None)))

    def test_gold_per_loop_uses_only_an_exact_native_integer(self):
        me = {**self.plugin.get_character_data.return_value, "gold": 8950}
        self.assertNotIn("gold_per_loop", self.plugin.collect(me))
        for amount in (0, -250, 725, -(2**53 - 1), 2**53 - 1):
            self.assertEqual(self.plugin.collect(dict(me, gold_per_loop=amount))["gold_per_loop"], amount)
        for amount in (True, 2**53, -(2**53), 125.0, "125", None):
            self.assertNotIn("gold_per_loop", self.plugin.collect(dict(me, gold_per_loop=amount)))

    def test_native_sp_readings_preserve_zero_and_keep_sources_independent(self):
        me = {**self.plugin.get_character_data.return_value, "sp": 42}
        self.assertNotIn("native_sp", self.plugin.collect(me))
        readings = self.plugin.collect(dict(me, sp_minute=0, sp_hour=12.5, sp_gained=-5))
        self.assertEqual(readings["sp"], 42)
        self.assertEqual(readings["native_sp"], {"per_minute": 0, "per_hour": 12.5, "gained": -5})
        for invalid in (True, float("inf"), float("nan"), 2**53, -(2**53), "5", None):
            readings = self.plugin.collect(dict(me, sp_minute=invalid, sp_gained=0))
            self.assertEqual(readings["native_sp"], {"gained": 0})
            self.assertNotIn("native_sp", self.plugin.collect(dict(me, sp_hour=invalid)))

    def test_no_progress_session_marker_changes_when_the_game_rejoins(self):
        first = self.plugin.collect(self.plugin.get_character_data())["game_session"]
        self.assertRegex(first, r"^[a-f0-9]{32}$")
        self.assertEqual(first, self.plugin.collect(self.plugin.get_character_data())["game_session"])
        self.plugin.joined_game()
        self.assertNotEqual(first, self.plugin.collect(self.plugin.get_character_data())["game_session"])

    def test_social_snapshot_projects_native_rosters_and_omits_player_ids(self):
        me = dict(self.plugin.get_character_data(), guild="Fixture", locale=self.plugin.VSRO)
        self.plugin.get_party.return_value = {
            1: {"name":" Blade ","level":51,"hp_percent":4,"mp_percent":11,"player_id":0,"x":0,"y":0},
            2: {"name":"Bard","player_id":400,"region":-17,"x":60,"y":-20,"leader":True,"guild":"Fixture"},
        }
        observed = {}
        with patch.object(self.plugin.phBot,"get_guild",create=True,return_value={3:{
            "name":"Mage","level":52,"online":0,"region":24,"authority":2**32-1,"donated_gp":800}}), \
             patch.object(self.plugin.phBot,"get_guild_union",create=True,return_value={4:{
                 "name":"Partner","master":"Master","count":6}}), \
             patch.object(self.plugin.phBot,"get_academy",create=True,return_value={"id":31,5:{
                 "name":"Apprentice","type":0,"online":1,"private":"omit"}}):
            report = self.plugin.collect(me, social=observed)
        self.assertEqual(report["party_size"],2)
        self.assertNotIn("social",report)
        bard, blade = observed["party"]
        self.assertEqual(bard["position"],{"region":65519,"x":60,"y":-20})
        self.assertEqual(bard["zone"], "Zone")
        self.assertNotIn("distance", bard)
        self.assertTrue(bard["leader"])
        self.assertNotIn("player_id",bard)
        self.assertIsNone(blade["position"])
        self.assertEqual(blade["hp"],4)
        self.assertIsNone(blade["mp"])
        self.assertFalse(observed["guild"][0]["online"])
        self.assertIsNone(observed["guild"][0]["region"])
        self.assertEqual(observed["game_locale"], 22)
        self.assertEqual(observed["guild"][0]["authority"], 2**32 - 1)
        self.assertNotIn("authorities", observed["guild"][0])
        self.assertEqual(observed["guild_union"][0]["master"],"Master")
        self.assertEqual(observed["academy"],[{"name":"Apprentice","level":None,"online":True,"member_type":0}])

    def test_nearby_spawns_track_outdoor_legs_and_use_observed_stops(self):
        plugin = self.plugin
        region = (93 << 8) | 135
        me = dict(plugin.get_character_data(), locale=plugin.VSRO, region=region, x=0, y=192)
        plugin.get_character_data.return_value = me
        plugin.get_party.return_value = {}
        config = {**self.config, "nearby_spawn_characters": [{"server": "Legion", "name": "Blade"}]}
        plugin.CONFIG.write_text(json.dumps(config))

        def text(value):
            encoded = value.encode("ascii")
            return struct.pack("<H", len(encoded)) + encoded

        def record(uid, name, section=region, x=100, y=180, life=1, guild="Native Guild", guild_id=0):
            return (struct.pack("<IBBBBBBIBI", 990001, 0, 0, 0, 0, 90, 2, 100, 7, 101)
                    + bytes((5, 0, 0))
                    + struct.pack("<IHfffHBBBH", uid, section, x, 0, y, 0, 0, 1, 0, 0)
                    + struct.pack("<IfffB", life, 40, 60, 100, 0) + text(name) + bytes(8) + text(guild)
                    + struct.pack("<I", guild_id) + text("") + bytes(16))

        def collect():
            social, nearby = {}, {}
            plugin.collect(me, nearby=nearby, social=social, publisher_config=config)
            return social["players"], nearby["players"]

        bodies = {990001: {"servername": "CHAR_EU_WOMAN_FIXTURE"}, 990999: {"servername": "MOB_TEST"}}
        items = {100: {"name": "Native Bow", "tid1": 1, "tid2": 6, "level": 72},
                 101: {"name": "Native Arrows", "tid1": 3, "tid2": 4},
                 102: {"name": "Native job suit", "tid1": 1, "tid2": 7}}
        with patch.object(plugin.phBot, "get_monster", side_effect=bodies.get, create=True), \
             patch.object(plugin.phBot, "get_item", side_effect=items.get, create=True), \
             patch.object(plugin.phBot, "get_players", return_value=None, create=True) as native_players, \
             patch.object(plugin.time, "monotonic", return_value=10) as clock:
            first = record(41, "Native Visitor")
            second = record(42, "Stationary Visitor")
            mixed = first + struct.pack("<I", 990999) + second
            plugin.handle_joymax(0x3017, struct.pack("<BH", 1, 3))
            plugin.handle_joymax(0x3019, mixed[:16])
            plugin.handle_joymax(0x3019, mixed[16:])
            plugin.handle_joymax(0x3018, b"")
            players, markers = collect()
            self.assertEqual(players["source"], "spawns")
            self.assertEqual([row["name"] for row in players["rows"]], ["Native Visitor"])
            self.assertEqual(markers, [{"name": "Native Visitor", "region": region, "x": 10.0, "y": 210.0}])
            self.assertEqual(players["rows"][0]["gear"], [
                {"name": "Native Bow", "model": 100, "level": 72, "degree": None, "plus": 7},
                {"name": "Native Arrows", "model": 101, "level": None, "degree": None, "plus": None}])
            self.assertIsNone(players["rows"][0]["level"])
            self.assertNotIn("_spawn_life_state", players["rows"][0])
            self.assertEqual(plugin.trace_targets(config, me), (["Native Visitor"], "spawns"))

            plugin.handle_joymax(0x30BF, struct.pack("<IBB", 41, 0, 2))
            self.assertEqual(plugin.trace_targets(config, me), ([], "spawns"))
            plugin.handle_joymax(0x30BF, struct.pack("<IBB", 41, 0, 1) + b"\x00")
            self.assertEqual(plugin.trace_targets(config, me), ([], "spawns"))
            plugin.handle_joymax(0x30BF, struct.pack("<IBB", 41, 0, 1))
            self.assertEqual(plugin.trace_targets(config, me), (["Native Visitor"], "spawns"))
            plugin.handle_joymax(0x3015, record(44, "NATIVE VISITOR", life=0) + b"\x04")
            self.assertEqual(plugin.trace_targets(config, me), ([], "spawns"))
            plugin.handle_joymax(0x3016, struct.pack("<I", 44))
            self.assertEqual(plugin.trace_targets(config, me), (["Native Visitor"], "spawns"))

            # A named guild or a positive guild ID independently rules out the actor.
            self.assertEqual(plugin.guild_invite_targets(config, me, []), {})
            plugin.handle_joymax(0x3015, record(44, "Guildless", x=600, y=0, guild="") + b"\x04")
            plugin.handle_joymax(0x3015, record(45, "Hidden guild", guild="", guild_id=17) + b"\x04")
            plugin.handle_joymax(0x3015, record(46, "Out of reach", x=601, y=0, guild="") + b"\x04")
            self.assertEqual(plugin.guild_invite_targets(config, me, []), {"Guildless": 44})
            self.assertEqual(plugin.guild_invite_targets(config, me, ["Guildless"]), {})
            plugin.handle_joymax(0x3038, struct.pack("<IBIB", 44, 8, 102, 0))
            self.assertEqual(plugin.guild_invite_targets(config, me, []), {})
            plugin.handle_joymax(0x3039, struct.pack("<IBI", 44, 8, 102))
            self.assertEqual(plugin.guild_invite_targets(config, me, []), {"Guildless": 44})
            plugin.handle_joymax(0x30BF, struct.pack("<IBB", 44, 0, 2))
            self.assertEqual(plugin.guild_invite_targets(config, me, []), {})
            for uid in (44, 45, 46):
                plugin.handle_joymax(0x3016, struct.pack("<I", uid))

            east = region + 1
            # Source X/Z use finer wire units. The accepted destination crosses
            # the outdoor section boundary at X=192 with a speed of 6 map units/s.
            plugin.handle_joymax(0xB021, struct.pack("<IBHhhhBHHfH", 41, 1, east, 100, 0, 180,
                                                    1, region, 19000, 0, 1800))
            clock.return_value = 11
            players, markers = collect()
            self.assertEqual(markers, [{"name": "Native Visitor", "region": east, "x": 196.0, "y": 210.0,
                                        "estimated": True}])
            self.assertTrue(players["rows"][0]["position"]["estimated"])
            clock.return_value = 13
            self.assertEqual(collect()[1][0]["x"], 202.0)
            plugin.handle_joymax(0xB023, struct.pack("<IHfffH", 41, east, 30, 0, 180, 0))
            self.assertEqual(collect()[1], [{"name": "Native Visitor", "region": east, "x": 195.0, "y": 210.0}])
            self.assertEqual(plugin.trace_targets(config, me), ([], "spawns"))
            self.assertEqual(plugin.trace_targets(config, dict(me, x=185)), (["Native Visitor"], "spawns"))

            plugin.handle_joymax(0xB021, struct.pack("<IBHhhhB", 41, 1, east, 150, 0, 180, 0))
            clock.return_value = 14
            self.assertEqual(collect()[1][0]["x"], 201.0)
            plugin.handle_joymax(0x3015, second + b"\x04")
            plugin.handle_joymax(0xB021, struct.pack("<IBBHBHHfH", 41, 0, 1, 0, 1, east, 1000, 0, 1800))
            players, markers = collect()
            self.assertEqual([pin["name"] for pin in markers], ["Stationary Visitor"])
            self.assertIsNone(players["rows"][0]["position"])
            plugin.handle_joymax(0x3015, record(43, "Incomplete")[:-3] + b"\x04")
            self.assertEqual(len(collect()[0]["rows"]), 2)

            plugin.handle_joymax(0x3016, struct.pack("<I", 41))
            plugin.handle_joymax(0x3017, struct.pack("<BH", 2, 1))
            plugin.handle_joymax(0x3019, struct.pack("<I", 42))
            plugin.handle_joymax(0x3018, b"")
            self.assertEqual(collect(), ({"source": "spawns", "rows": []}, []))
            plugin.handle_joymax(0x3015, first + b"\x04")
            native_players.return_value = {}
            self.assertEqual(collect(), ({"source": "nearby", "rows": []}, []))
            native_players.return_value = None
            plugin.teleported()
            self.assertIsNone(collect()[1])

            cave = (129 << 8) | 127
            me["region"] = cave - 65536
            me.update(x=-180, y=184)
            plugin.handle_joymax(0x3015, record(41, "Native Visitor", cave, 125, -75) + b"\x04")
            self.assertEqual(collect()[1], [{"name": "Native Visitor", "region": cave, "x": -179.5, "y": 184.5}])
            self.assertEqual(plugin.trace_targets(config, me), (["Native Visitor"], "spawns"))
            plugin.handle_joymax(0xB023, struct.pack("<IHfffH", 41, cave, 150, 0, 80, 0))
            self.assertEqual(collect()[1], [{"name": "Native Visitor", "region": cave, "x": -177.0, "y": 200.0}])
            me["region"] = cave + 1
            self.assertEqual(collect()[1], [])
            self.assertEqual(plugin.trace_targets(config, me), ([], "spawns"))

    def test_nearby_spawns_follow_mounts_and_apply_gait_to_the_active_actor(self):
        plugin = self.plugin
        region = (93 << 8) | 135
        me = dict(plugin.get_character_data(), locale=plugin.VSRO, region=region, x=0, y=192)
        plugin.get_character_data.return_value = me
        plugin.get_party.return_value = {}
        config = {**self.config, "nearby_spawn_characters": [{"server": "Legion", "name": "Blade"}]}
        plugin.CONFIG.write_text(json.dumps(config))

        def motion(uid, walk, run):
            return (struct.pack("<IHfffHBBBH", uid, region, 100, 0, 180, 0, 0, 1, 0, 0)
                    + struct.pack("<IfffB", 0, walk, run, 100, 0))

        def player(uid, mount=None):
            return (struct.pack("<I", 970001) + bytes((0, 0, 0, 0, 90, 0, 5, 0, 0))
                    + motion(uid, 40, 100) + b"\x07\x00Visitor"
                    + bytes((0, 0, 0, int(mount is not None), 0))
                    + (struct.pack("<I", mount) if mount is not None else b"")
                    + bytes(3 + 2 + 4 + 2 + 14 + 2))

        def ride(rider, mounted, uid):
            plugin.handle_joymax(0xB0CB, struct.pack("<BIBI", 1, rider, mounted, uid))

        def move(uid, source=None):
            frame = struct.pack("<IBHhhhB", uid, 1, region, 500, 0, 180, int(source is not None))
            if source is not None:
                frame += struct.pack("<HHfH", region, source, 0, 1800)
            plugin.handle_joymax(0xB021, frame)

        def marker():
            layers = {}
            plugin.collect(me, nearby=layers, publisher_config=config)
            return next((pin for pin in layers["players"] if pin["name"] == "Visitor"), None)

        bodies = {970001: {"servername": "CHAR_CH_MAN_FIXTURE"}, 970002: {"servername": "COS_C_HORSE_FIXTURE"},
                  970003: {"servername": "COS_T_FIXTURE"}}
        with patch.object(plugin.phBot, "get_monster", side_effect=bodies.get, create=True), \
             patch.object(plugin.time, "monotonic", return_value=10) as clock:
            horse = struct.pack("<I", 970002) + motion(700, 40, 100) + b"\x00"
            transport = (struct.pack("<I", 970003) + motion(701, 35, 75)
                         + b"\x00\x07\x00Visitor" + struct.pack("<BBI", 4, 0, 41))
            plugin.handle_joymax(0x3017, struct.pack("<BH", 1, 3))
            plugin.handle_joymax(0x3019, horse + transport + player(41))
            plugin.handle_joymax(0x3018, b"")
            self.assertEqual(marker()["x"], 10.0)
            ride(41, 1, 700)
            move(700)
            clock.return_value = 11
            self.assertEqual(marker()["x"], 20.0)
            self.assertTrue(marker()["estimated"])

            plugin.handle_joymax(0x30BF, struct.pack("<IBB", 41, 1, 2))
            clock.return_value = 12
            self.assertAlmostEqual(marker()["x"], 24.0)
            plugin.handle_joymax(0x30D0, struct.pack("<Iff", 700, 80, 120))
            clock.return_value = 13
            self.assertAlmostEqual(marker()["x"], 32.0)
            plugin.handle_joymax(0x30D0, struct.pack("<Iff", 41, 30, 50))
            clock.return_value = 14
            self.assertAlmostEqual(marker()["x"], 40.0)

            plugin.handle_joymax(0x3016, struct.pack("<I", 700))
            self.assertIsNone(marker())
            ride(41, 0, 700)
            plugin.handle_joymax(0x3015, horse + b"\x04")
            move(700, source=2200)
            self.assertIsNone(marker())
            move(41, source=2200)
            clock.return_value = 15
            self.assertAlmostEqual(marker()["x"], 25.0)

            plugin.handle_joymax(0x3015, player(41, mount=702) + b"\x04")
            plugin.handle_joymax(0xB023, struct.pack("<IHfffH", 702, region, 280, 0, 180, 0))
            self.assertEqual(marker()["x"], 28.0)
            self.assertNotIn("estimated", marker())

    def test_nearby_spawns_use_native_skill_attributes_to_read_inline_buff_widths(self):
        plugin = self.plugin
        region = (93 << 8) | 135
        me = dict(plugin.get_character_data(), locale=plugin.VSRO, region=region, x=0, y=192)
        plugin.get_character_data.return_value = me
        plugin.get_party.return_value = {}
        config = {**self.config, "nearby_spawn_characters": [{"server": "Legion", "name": "Blade"}],
                  "mastery_catalogs": {"Legion": "Legion.db3"}}
        config_dir, data_dir = self.root / "Config", self.root / "Data"
        config_dir.mkdir()
        data_dir.mkdir()
        catalog = data_dir / "Legion.db3"
        with closing(sqlite3.connect(catalog)) as db:
            db.executescript("""
                CREATE TABLE skills(id INTEGER PRIMARY KEY, servername TEXT, attributes TEXT);
                INSERT INTO skills VALUES(801, 'SKILL_FIXTURE_A', '17012132810,6386804'),
                    (802, 'SKILL_FIXTURE_B', '6386804,1701213281,1836542056'),
                    (803, 'SKILL_FIXTURE_C', '1701213281'),
                    (804, 'SKILL_FIXTURE_D', NULL);
            """)

        def buff(skill, creator=b""):
            return struct.pack("<II", skill, 12345) + creator

        def motion(uid, buffs):
            return (struct.pack("<IHfffHBBBH", uid, region, 100, 0, 180, 0, 0, 1, 0, 0)
                    + struct.pack("<IfffB", 0, 40, 60, 100, len(buffs)) + b"".join(buffs))

        def player(uid, name, *buffs):
            encoded = name.encode("ascii")
            return (struct.pack("<I", 960001) + bytes((0, 0, 0, 0, 90, 0, 5, 0, 0))
                    + motion(uid, buffs) + struct.pack("<H", len(encoded)) + encoded
                    + bytes(8 + 2 + 4 + 2 + 14 + 2))

        def group(*records):
            plugin.handle_joymax(0x3017, struct.pack("<BH", 1, len(records)))
            chunk = b"".join(records)
            plugin.handle_joymax(0x3019, chunk[:36])
            plugin.handle_joymax(0x3019, chunk[36:])
            plugin.handle_joymax(0x3018, b"")

        def visible():
            social, layers = {}, {}
            plugin.collect(me, nearby=layers, social=social, publisher_config=config)
            self.assertEqual(social["players"]["source"], "spawns")
            names = {row["name"] for row in social["players"]["rows"]}
            self.assertEqual({pin["name"] for pin in layers["players"]}, names)
            return names

        bodies = {960001: {"servername": "CHAR_CH_MAN_FIXTURE"}, 960002: {"servername": "COS_C_HORSE_FIXTURE"}}
        skills = {801: {"servername": "SKILL_FIXTURE_A"}, 802: {"servername": "SKILL_FIXTURE_B"},
                  803: {"servername": "skill_fixture_c"}, 804: {"servername": "SKILL_FIXTURE_D"}}
        with patch.object(plugin, "CONFIG", config_dir / "Sroster.json"), \
             patch.object(plugin.phBot, "get_monster", side_effect=bodies.get, create=True), \
             patch.object(plugin.phBot, "get_skill", side_effect=skills.get, create=True):
            plugin.CONFIG.write_text(json.dumps(config))
            horse = struct.pack("<I", 960002) + motion(700, [buff(802, b"\x00")]) + b"\x00"
            group(horse, player(41, "Mixed buffs", buff(801), buff(802, b"\x01")), player(42, "Following row"))
            plugin.handle_joymax(0x3015, player(43, "Single actor", buff(802, b"\x00")) + b"\x04")
            names = {"Mixed buffs", "Following row", "Single actor"}
            self.assertEqual(visible(), names)

            for unqualified in (buff(802, b"\x02"), buff(803, b"\x00"), buff(804), buff(999)):
                plugin.handle_joymax(0x3015, player(44, "Unsupported", unqualified) + b"\x04")
            group(player(45, "Known prefix", buff(801)), player(46, "Unknown skill", buff(999)),
                  player(47, "Past unknown width"))
            self.assertEqual(visible(), names | {"Known prefix"})

            without_tag = data_dir / "WithoutTag.db3"
            with closing(sqlite3.connect(without_tag)) as db:
                db.executescript("""
                    CREATE TABLE skills(id INTEGER PRIMARY KEY, servername TEXT, attributes TEXT);
                    INSERT INTO skills VALUES(801, 'SKILL_FIXTURE_A', '6386804');
                """)
            config["mastery_catalogs"]["Legion"] = without_tag.name
            visible()  # The normal observation picks up a changed catalog selection.
            plugin.handle_joymax(0x3015, player(48, "Unqualified catalog", buff(801)) + b"\x04")
            plugin.handle_joymax(0x3015, player(49, "Without buffs") + b"\x04")
            self.assertEqual(visible(), names | {"Known prefix", "Without buffs"})

    def test_nearby_spawn_groups_continue_past_native_npcs_monsters_and_drops(self):
        plugin = self.plugin
        region = (93 << 8) | 135
        me = dict(plugin.get_character_data(), locale=plugin.VSRO, region=region, x=0, y=192)
        plugin.get_character_data.return_value = me
        plugin.get_party.return_value = {}
        config = {**self.config, "nearby_spawn_characters": [{"server": "Legion", "name": "Blade"}],
                  "mastery_catalogs": {"Legion": "Legion.db3"}}
        config_dir, data_dir = self.root / "Config", self.root / "Data"
        config_dir.mkdir()
        data_dir.mkdir()
        with closing(sqlite3.connect(data_dir / "Legion.db3")) as db:
            db.executescript("""
                CREATE TABLE monsters(id INTEGER PRIMARY KEY, servername TEXT, tid1 INTEGER, tid2 INTEGER, tid3 INTEGER);
                INSERT INTO monsters VALUES(9001, 'NPC_SKILLED_FIXTURE', 2, 2, 0),
                    (9002, 'MOB_FIELD_FIXTURE', 2, 1, 1), (9003, 'MOB_JOB_FIXTURE', 2, 1, 3),
                    (9004, 'STRUCTURE_GATE_PULLEY_FIXTURE', 2, 2, 1),
                    (9005, 'NPC_UNSUPPORTED_FIXTURE', 2, 3, 9), (9006, 'NPC_WRONG_CODE', 2, 2, 0);
                CREATE TABLE teleport(model INTEGER);
                INSERT INTO teleport VALUES(1005);
            """)

        def text(value):
            encoded = value.encode("ascii")
            return struct.pack("<H", len(encoded)) + encoded

        def position(uid):
            return struct.pack("<IHfffH", uid, region, 100, 0, 180, 0)

        def motion(uid):
            return position(uid) + struct.pack("<BBBHIfffB", 0, 1, 0, 0, 1, 40, 60, 100, 0)

        def npc(model, uid, tail):
            return struct.pack("<I", model) + motion(uid) + tail

        def player(uid, name):
            return (struct.pack("<I", 960001) + bytes((0, 0, 0, 0, 90, 0, 5, 0, 0))
                    + motion(uid) + text(name) + bytes(8 + 2 + 4 + 2 + 14 + 2))

        def drop(model, uid, prefix, ownership):
            return struct.pack("<I", model) + prefix + position(uid) + ownership + b"\x01"

        def group(*records):
            plugin.handle_joymax(0x3017, struct.pack("<BH", 1, len(records)))
            data = b"".join(records)
            for offset in range(0, len(data), 27):
                plugin.handle_joymax(0x3019, data[offset:offset + 27])
            plugin.handle_joymax(0x3018, b"")

        def assert_visible(names):
            social, layers = {}, {}
            plugin.collect(me, nearby=layers, social=social, publisher_config=config)
            self.assertEqual(social["players"]["source"], "spawns")
            self.assertEqual({row["name"] for row in social["players"]["rows"]}, names)
            self.assertEqual({pin["name"] for pin in layers["players"]}, names)
            self.assertFalse(plugin.nearby_spawns.vehicle_motion)

        codes = {9001: "NPC_SKILLED_FIXTURE", 9002: "MOB_FIELD_FIXTURE", 9003: "MOB_JOB_FIXTURE",
                 9004: "STRUCTURE_GATE_PULLEY_FIXTURE", 9005: "NPC_UNSUPPORTED_FIXTURE",
                 9006: "NPC_OTHER_CODE", 960001: "CHAR_CH_WOMAN_FIXTURE"}
        bodies = {model: {"servername": code} for model, code in codes.items()}
        items = {model: {"servername": f"ITEM_FIXTURE_{model}", "tid1": kind, "tid2": family, "tid3": subtype}
                 for model, kind, family, subtype in ((1, 3, 5, 0), (1001, 1, 6, 1), (1002, 3, 8, 1),
                                                      (1003, 3, 9, 0), (1004, 3, 1, 0), (1005, 3, 9, 0),
                                                      (9005, 2, 5, 0))}
        with patch.object(plugin, "CONFIG", config_dir / "Sroster.json"), \
             patch.object(plugin.phBot, "get_monster", side_effect=bodies.get, create=True), \
             patch.object(plugin.phBot, "get_item", side_effect=items.get, create=True):
            plugin.CONFIG.write_text(json.dumps(config))
            town = npc(9001, 201, b"\x07" + text("Local NPC") + b"\x02\x03\x11" + bytes(5))
            guardian = npc(9004, 202, b"\x00")
            wolf = npc(9002, 203, b"\x00\x08")
            job = npc(9003, 204, b"\x02\x01\x11\x03\x12")
            gold = drop(1, 301, struct.pack("<I", 1200), b"\x00")
            gear = drop(1001, 302, b"\x04", b"\x01" + struct.pack("<I", 512))
            trade = drop(1002, 303, text("Trade owner"), b"\x00")
            quest = drop(1003, 304, text("Quest owner"), b"\x00")
            potion = drop(1004, 305, b"", b"\x00")
            group(town, guardian, player(41, "In town"), wolf, job, gold, gear, trade, quest, potion,
                  player(42, "In field"))
            names = {"In town", "In field"}
            assert_visible(names)

            for row in (drop(9005, 205, b"", b"\x00"), npc(9006, 206, b"\x00"), npc(9002, 207, b"\x08"),
                        drop(1, 306, struct.pack("<I", 500), b"\x02"), drop(1005, 307, text("Owner"), b"\x00")):
                group(player(43, "Known prefix"), row, player(44, "Past unsupported record"))
            assert_visible(names | {"Known prefix"})

            config["mastery_catalogs"] = {"Other server": "Legion.db3"}
            assert_visible(names | {"Known prefix"})
            group(town, player(45, "Unqualified NPC"))
            group(potion, player(46, "Item classification only"))
            assert_visible(names | {"Known prefix", "Item classification only"})

    def test_nearby_spawn_groups_continue_past_portals_skill_zones_pets_and_fortifications(self):
        plugin = self.plugin
        region = (93 << 8) | 135
        me = dict(plugin.get_character_data(), locale=plugin.VSRO, region=region, x=0, y=192)
        plugin.get_character_data.return_value = me
        plugin.get_party.return_value = {}
        config = {**self.config, "nearby_spawn_characters": [{"server": "Legion", "name": "Blade"}],
                  "mastery_catalogs": {"Legion": "Legion.db3"}}
        config_dir, data_dir = self.root / "Config", self.root / "Data"
        config_dir.mkdir()
        data_dir.mkdir()
        types = [(9001, "NPC_FERRY_FIXTURE", 2, 0), (9103, "COS_P_FELLOW_FIXTURE", 3, 3),
                 (9104, "COS_P_PICK_FIXTURE", 3, 4), (9105, "COS_GUILD_FIXTURE", 3, 5),
                 (9106, "MOB_QT_CAPTURED_FIXTURE", 3, 6), (9107, "NPC_CH_QT_MOON_FIXTURE", 3, 7),
                 (9108, "NPC_CH_QT_FLAME_FIXTURE", 3, 8), (9204, "COS_GUARD_FIXTURE", 4, 4),
                 (9303, "STRUCTURE_GATE_FIXTURE", 5, 3)]
        with closing(sqlite3.connect(data_dir / "Legion.db3")) as db:
            db.executescript("""
                CREATE TABLE monsters(id INTEGER PRIMARY KEY, servername TEXT, tid1 INTEGER, tid2 INTEGER, tid3 INTEGER);
                CREATE TABLE teleport(id INTEGER, model INTEGER);
                INSERT INTO teleport VALUES(1, 2094), (1, 2094), (6, 3100), (8, 3101), (9, 9001), (10, 3102);
            """)
            db.executemany("INSERT INTO monsters VALUES(?, ?, 2, ?, ?)", types)
            db.commit()

        def text(value):
            encoded = value.encode("ascii")
            return struct.pack("<H", len(encoded)) + encoded

        def position(uid):
            return struct.pack("<IHfffH", uid, region, 100, 0, 180, 0)

        def motion(uid):
            return position(uid) + struct.pack("<BBBHIfffB", 0, 1, 0, 0, 1, 40, 60, 100, 0)

        def npc(model, uid, tail, before_motion=b""):
            return struct.pack("<I", model) + before_motion + motion(uid) + tail

        def player(uid, name):
            return (struct.pack("<I", 960001) + bytes((0, 0, 0, 0, 90, 0, 5, 0, 0))
                    + motion(uid) + text(name) + bytes(8 + 2 + 4 + 2 + 14 + 2))

        def portal(model, uid, flags, tail=b""):
            return struct.pack("<I", model) + position(uid) + flags + tail

        def group(*records):
            plugin.handle_joymax(0x3017, struct.pack("<BH", 1, len(records)))
            data = b"".join(records)
            plugin.handle_joymax(0x3019, data[:37])
            plugin.handle_joymax(0x3019, data[37:])
            plugin.handle_joymax(0x3018, b"")

        def assert_visible(names):
            social, layers = {}, {}
            plugin.collect(me, nearby=layers, social=social, publisher_config=config)
            self.assertEqual(social["players"]["source"], "spawns")
            self.assertEqual({row["name"] for row in social["players"]["rows"]}, names)
            self.assertEqual({pin["name"] for pin in layers["players"]}, names)
            self.assertFalse(plugin.nearby_spawns.vehicle_motion)

        bodies = {model: {"servername": code} for model, code, _, _ in types}
        bodies[960001] = {"servername": "CHAR_CH_MAN_FIXTURE"}
        items = {3102: {"servername": "ITEM_QS_FIXTURE", "tid1": 3, "tid2": 9, "tid3": 0}}
        owner = struct.pack("<I", 77)
        with patch.object(plugin, "CONFIG", config_dir / "Sroster.json"), \
             patch.object(plugin.phBot, "get_monster", side_effect=bodies.get, create=True), \
             patch.object(plugin.phBot, "get_item", side_effect=items.get, create=True):
            plugin.CONFIG.write_text(json.dumps(config))
            gate = portal(2094, 200, b"\x00\x00\x00\x01", bytes(8))
            dimension = portal(3100, 201, b"\x00\x00\x00\x06", text("Portal owner") + owner)
            store = portal(3101, 202, b"\x02\x01\x04\x00", bytes(5))
            ferry = npc(9001, 203, b"\x00")
            zone = struct.pack("<IHI", 0xFFFFFFFF, 2, 11784) + position(204)
            fellow = npc(9103, 205, b"\x00" + text("Fellow") + text("Owner") + b"\x03\x01" + owner)
            pick = npc(9104, 206, b"\x03" + text("Alias") + b"\x01\x11" + text("Pick") + text("Owner")
                       + b"\x04" + owner)
            soldier = npc(9105, 207, b"\x00" + text("Owner") + b"\x03\x00" + struct.pack("<I", 4) + owner)
            captured = npc(9106, 208, b"\x00" + text("Owner") + owner)
            moon, flame = (npc(model, uid, b"\x00" + owner) for model, uid in ((9107, 209), (9108, 210)))
            guard = npc(9204, 211, b"\x02\x01\x11" + struct.pack("<I", 4) + text("Guild"))
            wall = npc(9303, 212, b"\x00", struct.pack("<IIH", 1200, 303, 1))
            group(gate, dimension, store, ferry, zone, player(41, "At the gate"), fellow, pick, soldier, captured,
                  moon, flame, guard, wall, player(42, "After the siege line"))
            names = {"At the gate", "After the siege line"}
            assert_visible(names)

            for row in (portal(2094, 213, b"\x00\x00\x00\x09"), portal(3102, 214, b"\x00\x00\x00\x00"),
                        npc(9104, 215, b"\x04"), struct.pack("<I", 0xFFFFFFFE) + position(216)):
                group(player(43, "Known player"), row, player(44, "Unknown boundary"))
            assert_visible(names | {"Known player"})

    def test_nearby_masked_spawns_keep_the_players_own_name_gear_and_position(self):
        plugin = self.plugin
        region = (93 << 8) | 135
        me = dict(plugin.get_character_data(), locale=plugin.VSRO, region=region, x=0, y=192)
        plugin.get_character_data.return_value = me
        plugin.get_party.return_value = {}
        config = {**self.config, "nearby_spawn_characters": [{"server": "Legion", "name": "Blade"}],
                  "mastery_catalogs": {"Legion": "Legion.db3"}}
        config_dir, data_dir = self.root / "Config", self.root / "Data"
        config_dir.mkdir()
        data_dir.mkdir()
        with closing(sqlite3.connect(data_dir / "Legion.db3")) as db:
            db.executescript("""
                CREATE TABLE monsters(id INTEGER PRIMARY KEY, servername TEXT, tid1 INTEGER, tid2 INTEGER, tid3 INTEGER);
                INSERT INTO monsters VALUES(1947, 'MOB_CH_TIGER', 2, 1, 1), (1948, 'MOB_OTHER', 2, 1, 1),
                    (960002, 'CUSTOM_PLAYER_BODY_FIXTURE', 1, 0, 0);
            """)

        def text(value):
            encoded = value.encode("ascii")
            return struct.pack("<H", len(encoded)) + encoded

        def player(uid, name, mask=b"\x00", model=960001):
            worn = struct.pack("<IBBBBBBIB", model, 0, 0, 0, 0, 90, 1, 6101, 7)
            motion = (struct.pack("<IHfffHBBBH", uid, region, 150, 0, 200, 0, 0, 1, 0, 0)
                      + struct.pack("<IfffB", 1, 40, 60, 100, 0))
            return (worn + b"\x05\x00" + mask + motion + text(name) + bytes(8) + text("Native Guild")
                    + bytes(4) + text("") + bytes(16))

        def group(*records):
            plugin.handle_joymax(0x3017, struct.pack("<BH", 1, len(records)))
            data = b"".join(records)
            plugin.handle_joymax(0x3019, data[:25])
            plugin.handle_joymax(0x3019, data[25:])
            plugin.handle_joymax(0x3018, b"")

        def assert_visible(names):
            social, layers = {}, {}
            plugin.collect(me, nearby=layers, social=social, publisher_config=config)
            self.assertEqual(social["players"]["source"], "spawns")
            self.assertEqual({row["name"] for row in social["players"]["rows"]}, names)
            self.assertEqual({pin["name"] for pin in layers["players"]}, names)
            for row in social["players"]["rows"]:
                self.assertEqual(row["guild"], "Native Guild")
                self.assertEqual(row["position"], {"region": region, "x": 15.0, "y": 212.0})
                self.assertEqual(row["gear"], [{"name": "Native Bow", "model": 6101, "level": 72,
                                                "degree": 8, "plus": 7}])

        models = {1947: "MOB_CH_TIGER", 1948: "MOB_MISMATCHED", 960001: "CHAR_CH_MAN_FIXTURE",
                  960002: "CUSTOM_PLAYER_BODY_FIXTURE", 960003: "CHAR_EU_WOMAN_FIXTURE"}
        bodies = {model: {"servername": code} for model, code in models.items()}
        items = {6101: {"name": "Native Bow", "tid1": 1, "tid2": 6, "level": 72, "degree": 8}}
        with patch.object(plugin, "CONFIG", config_dir / "Sroster.json"), \
             patch.object(plugin.phBot, "get_monster", side_effect=bodies.get, create=True), \
             patch.object(plugin.phBot, "get_item", side_effect=items.get, create=True):
            plugin.CONFIG.write_text(json.dumps(config))
            monster = struct.pack("<BI", 1, 1947)
            clone = struct.pack("<BIBBII", 1, 960002, 10, 2, 6601, 6602)
            group(player(41, "Masked player", monster), player(42, "Player clone", clone), player(43, "Next player"))
            plugin.handle_joymax(0x3015, player(44, "Custom player", model=960002) + b"\x04")
            names = {"Masked player", "Player clone", "Next player", "Custom player"}
            assert_visible(names)

            for unknown in (b"\x02", struct.pack("<BI", 1, 0), struct.pack("<BI", 1, 1948),
                            struct.pack("<BIBB", 1, 960002, 10, 255)):
                group(player(45, "Known prefix"), player(46, "Unknown mask", unknown), player(47, "Past unknown"))
            assert_visible(names | {"Known prefix"})

            config["mastery_catalogs"] = {}
            assert_visible(names | {"Known prefix"})
            native_clone = struct.pack("<BIBB", 1, 960003, 10, 0)
            plugin.handle_joymax(0x3015, player(48, "Clone without catalog", native_clone) + b"\x04")
            plugin.handle_joymax(0x3015, player(49, "Unqualified monster", monster) + b"\x04")
            assert_visible(names | {"Known prefix", "Clone without catalog"})

    def test_nearby_gear_follows_native_equip_and_unequip_for_the_current_player(self):
        plugin = self.plugin
        region = (93 << 8) | 135
        me = dict(plugin.get_character_data(), locale=plugin.VSRO, region=region, x=0, y=192)
        plugin.get_character_data.return_value = me
        plugin.get_party.return_value = {}
        config = {**self.config, "nearby_spawn_characters": [{"server": "Legion", "name": "Blade"}]}
        plugin.CONFIG.write_text(json.dumps(config))

        def spawn(uid, name):
            encoded = name.encode("ascii")
            motion = (struct.pack("<IHfffHBBBH", uid, region, 100, 0, 180, 0, 0, 1, 0, 0)
                      + struct.pack("<IfffB", 1, 40, 60, 100, 0))
            worn = struct.pack("<IBBBBBBIBIBI", 960001, 0, 0, 0, 0, 90, 3, 701, 4, 703, 8, 705)
            avatars = struct.pack("<BBIBB", 5, 1, 708, 3, 0)
            return (worn + avatars + motion + struct.pack("<H", len(encoded)) + encoded
                    + bytes(8 + 2 + 4 + 2 + 14 + 2) + b"\x04")

        def change(opcode, uid, slot, model, suffix=b""):
            plugin.handle_joymax(opcode, struct.pack("<IBI", uid, slot, model) + suffix)

        def observe():
            social, layers = {}, {}
            plugin.collect(me, nearby=layers, social=social, publisher_config=config)
            result = social["players"]
            self.assertEqual(result["source"], "spawns")
            self.assertEqual({pin["name"] for pin in layers["players"]}, {row["name"] for row in result["rows"]})
            for row in result["rows"]:
                self.assertEqual(row["position"], {"region": region, "x": 10.0, "y": 210.0})
                self.assertEqual(len(row["gear"]), len({item["model"] for item in row["gear"]}))
                self.assertTrue(all(set(item) == {"name", "model", "level", "degree", "plus"}
                                    for item in row["gear"]))
            return {row["name"]: {item["model"]: (item["name"], item["plus"]) for item in row["gear"]}
                    for row in result["rows"]}

        models = {701: ("Old Mail", 1, 1, 3), 702: ("New Mail", 1, 11, 3),
                  703: ("Bow", 1, 6, 6), 704: ("Spear", 1, 6, 4), 705: ("Arrows", 3, 4, 1),
                  706: ("Bolts", 3, 4, 2), 707: ("Shield", 1, 4, 2), 708: ("Hat", 1, 13, 1),
                  709: ("Dress", 1, 13, 2), 710: ("Spirit", 1, 14, 1), 711: ("Ring", 1, 12, 3)}
        items = {model: {"name": name, "tid1": kind, "tid2": family, "tid3": subtype}
                 for model, (name, kind, family, subtype) in models.items()}
        with patch.object(plugin.phBot, "get_monster", return_value={"servername": "CHAR_CH_MAN_FIXTURE"}, create=True), \
             patch.object(plugin.phBot, "get_item", side_effect=items.get, create=True):
            plugin.handle_joymax(0x3015, spawn(41, "Visitor"))
            plugin.handle_joymax(0x3015, spawn(42, "Other visitor"))
            original = {701: ("Old Mail", 4), 703: ("Bow", 8), 705: ("Arrows", None), 708: ("Hat", 3)}
            self.assertEqual(observe(), {"Visitor": original, "Other visitor": original})

            change(0x3038, 41, 1, 702, b"\x0a")
            change(0x3038, 41, 6, 704, b"\x05")
            change(0x3038, 41, 6, 704, b"\x0b")
            change(0x3039, 41, 6, 703)
            change(0x3038, 41, 7, 706)
            change(0x3038, 41, 1, 709, b"\x02")
            change(0x3038, 41, 3, 710, b"\x00")
            change(0x3039, 41, 0, 708)
            change(0x3038, 41, 11, 711, b"\x04")
            updated = {702: ("New Mail", 10), 704: ("Spear", 11), 706: ("Bolts", None),
                       709: ("Dress", 2), 710: ("Spirit", 0)}
            self.assertEqual(observe(), {"Visitor": updated, "Other visitor": original})

            change(0x3039, 41, 2, 702)
            change(0x3038, 41, 6, 703)
            change(0x3038, 41, 1, 701, b"\x0c\x01")
            change(0x3038, 41, 6, 900, b"\x09")
            change(0x3039, 41, 7, 706, b"\x00")
            change(0x3038, 99, 1, 701, b"\x02")
            self.assertEqual(observe(), {"Visitor": updated, "Other visitor": original})

            change(0x3038, 41, 7, 707, b"\x06")
            change(0x3039, 41, 6, 704)
            change(0x3039, 41, 4, 709)
            self.assertEqual(observe(), {"Visitor": {702: ("New Mail", 10), 707: ("Shield", 6),
                                                     710: ("Spirit", 0)}, "Other visitor": original})
            plugin.handle_joymax(0x3016, struct.pack("<I", 41))
            change(0x3038, 41, 6, 704, b"\x01")
            self.assertEqual(observe(), {"Other visitor": original})
            plugin.handle_joymax(0x3015, spawn(41, "Returned visitor"))
            self.assertEqual(observe(), {"Returned visitor": original, "Other visitor": original})

    def test_native_guild_ranks_match_the_current_roster_without_a_union(self):
        plugin = self.plugin
        me = dict(plugin.get_character_data(), locale=plugin.VSRO, guild="Fixture")
        plugin.get_character_data.return_value = me
        native = {71: {"name": "Blade", "authority": 0}, 72: {"name": "Leader", "online": 0},
                  73: {"name": "Éclaireur", "authority": 2**32 - 1}}

        def text(value):
            encoded = value.encode("cp1252")
            return struct.pack("<H", len(encoded)) + encoded

        def member(member_id, name, rank):
            return (struct.pack("<I", member_id) + text(name) + struct.pack("<BB5I", rank, 51, 0, 0, 0, 0, 0)
                    + text("Private title") + struct.pack("<IBB", 1907, 0, 1))

        original = (struct.pack("<I", 901) + text("Fixture") + struct.pack("<BI", 4, 5978)
                    + text("Private notice") + text("Private body") + struct.pack("<IBB", 0, 0, 3)
                    + member(71, "Blade", 10) + member(72, "Leader", 0) + member(73, "Éclaireur", 5) + b"\0")

        def block(data):
            plugin.handle_joymax(0x34B3, b"")
            for part in (data[:11], data[11:62], data[62:]):
                plugin.handle_joymax(0x3101, part)
            plugin.handle_joymax(0x34B4, b"")

        def observe(character=me):
            return plugin.social_snapshot(character, {}, {})

        def ranks(character=me):
            return {row["name"]: row["member_class"] for row in observe(character)["guild"]
                    if "member_class" in row}

        with patch.object(plugin.phBot, "get_guild", return_value=native, create=True) as get_guild, \
             patch.object(plugin.phBot, "get_guild_union", return_value={}, create=True), \
             patch.object(plugin.phBot, "get_encoding", return_value="cp1252", create=True):
            plugin.connected()
            plugin.joined_game()
            plugin.handle_joymax(0x3101, original)
            plugin.handle_joymax(0x34B4, b"")
            self.assertEqual(ranks(), {})
            block(original)
            expected = {"Blade": 10, "Leader": 0, "Éclaireur": 5}
            self.assertEqual(ranks(), expected)
            block(original[:-1] + b"\x01" + struct.pack("<IBI", 9487, 0, 300_000))
            self.assertEqual(ranks(), expected)
            self.assertEqual(observe()["guild_union"], [])
            self.assertNotIn("Private", json.dumps(observe()))
            self.assertNotIn("id", observe()["guild"][0])
            self.assertEqual(ranks(dict(me, guild="Other")), {})
            self.assertEqual(ranks(dict(me, name="Unexpected")), {})
            self.assertEqual(ranks(dict(me, locale=18)), {})
            get_guild.return_value = {**native, 73: {"name": "Another"}}
            self.assertEqual(ranks(), {})
            get_guild.return_value = {71: native[71], 72: native[72], 74: native[73]}
            self.assertEqual(ranks(), {})
            get_guild.return_value = native

            handover = (b"\x16\x02\x54" + struct.pack("<IBIB", 71, 0, 2**32 - 1, 1)
                        + struct.pack("<IBIB", 72, 10, 0, 0))
            plugin.handle_joymax(0x38F5, handover)
            self.assertEqual(ranks(), {"Blade": 0, "Leader": 10, "Éclaireur": 5})
            plugin.handle_joymax(0x38F5, b"\x06" + struct.pack("<IBBBB", 73, 0x27, 52, 1, 99) + text("Scout"))
            self.assertEqual(ranks(), {})
            native[73]["name"] = "Scout"
            self.assertEqual(ranks(), {"Blade": 0, "Leader": 10, "Scout": 99})
            plugin.handle_joymax(0x38F5, b"\x03" + struct.pack("<IB", 72, 1))
            del native[72]
            plugin.handle_joymax(0x38F5, b"\x02" + member(74, "Guest", 10))
            native[74] = {"name": "Guest"}
            self.assertEqual(ranks(), {"Blade": 0, "Scout": 99, "Guest": 10})
            plugin.handle_joymax(0x38F5, handover[:-1])
            self.assertEqual(ranks(), {})

            native.clear()
            native.update({71: {"name": "Blade"}, 72: {"name": "Leader"}, 73: {"name": "Éclaireur"}})
            block(original[:-1])
            self.assertEqual(ranks(), {})
            plugin.handle_joymax(0xB0F0, b"\x01" + original)
            self.assertEqual(ranks(), expected)
            plugin.handle_joymax(0x38F5, b"\x01")
            self.assertEqual(ranks(), {})
            block(original)
            plugin.disconnected()
            self.assertEqual(ranks(), {})

    def test_academy_notice_follows_the_current_camp_and_exact_native_text(self):
        plugin = self.plugin
        me = dict(plugin.get_character_data(), locale=plugin.VSRO, guild="")
        plugin.get_character_data.return_value = me
        camp_id = 237
        native = {"id": camp_id, 6699: {"name": "Blade", "type": 0, "online": 1, "level": 51}}

        def text(value):
            encoded = value.encode("cp1252")
            return struct.pack("<H", len(encoded)) + encoded

        member = (struct.pack("<III", camp_id, 6699, 1907) + text("Blade")
                  + struct.pack("<BB16sBBiBIHhhh", 0, 51, bytes(16), 51, 51, 0, 0, 0x10001, 25000, 1, 2, 3)
                  + text("Blade"))
        header = struct.pack("<I16sB", camp_id, bytes(16), 5)

        def packet(title, body):
            return header + text(title) + text(body) + b"\x01" + member

        def observe():
            return plugin.social_snapshot(me, {}, {})

        with patch.object(plugin.phBot, "get_academy", return_value=native, create=True) as get_academy, \
             patch.object(plugin.phBot, "get_encoding", return_value="cp1252", create=True):
            self.assertNotIn("academy_notice", observe())
            plugin.handle_joymax(0x3C81, packet("Résumé", "Bring supplies.\nMeet outside."))
            frame = observe()
            self.assertEqual(frame["academy_notice"], {"title": "Résumé", "body": "Bring supplies.\nMeet outside."})
            self.assertEqual(frame["game_locale"], 22)
            self.assertEqual(frame["academy"][0]["member_type"], 0)
            self.assertNotIn("id", frame["academy"][0])
            self.assertNotIn(str(camp_id), json.dumps(frame))

            plugin.handle_joymax(0x3C80, b"\x07" + text("Updated") + text("Tomorrow"))
            self.assertEqual(observe()["academy_notice"]["body"], "Tomorrow")
            get_academy.return_value = {"id": camp_id, 1241: {"name": "Other member"}}
            self.assertNotIn("academy_notice", observe())
            get_academy.return_value = {"id": 99, 6699: native[6699]}
            self.assertNotIn("academy_notice", observe())
            get_academy.return_value = native
            self.assertNotIn("academy_notice", observe())

            plugin.handle_joymax(0xB470, b"\x01" + packet("", ""))
            self.assertEqual(observe()["academy_notice"], {"title": "", "body": ""})
            plugin.handle_joymax(0x3C80, b"\x0a\x01" + packet("Joined", "Current camp"))
            self.assertEqual(observe()["academy_notice"]["title"], "Joined")
            plugin.handle_joymax(0x3C81, packet("Truncated", "Title")[:-1])
            self.assertNotIn("academy_notice", observe())

            plugin.handle_joymax(0x3C81, packet("Valid", "Current camp"))
            plugin.handle_joymax(0x3C80, b"\x01")
            self.assertNotIn("academy_notice", observe())
            plugin.handle_joymax(0x3C81, packet("Again", "Current camp"))
            plugin.joined_game()
            self.assertNotIn("academy_notice", observe())

    def test_party_locations_use_native_zones_and_comparable_coordinates(self):
        # The reporter is just west of an outdoor section boundary.
        me = {"name": "Blade", "guild": "", "region": (92 << 8) | 135, "x": 190, "y": 10}
        outdoor_region = (92 << 8) | 136
        party = {
            1: {"name": "Bard", "player_id": 1, "x": 193, "y": 14},
            2: {"name": "Same spot", "player_id": 2, "x": 190, "y": 10},
            3: {"name": "Unspawned", "player_id": 0, "x": 0, "y": 0, "region": outdoor_region},
            4: {"name": "Cave", "player_id": 4, "x": 193, "y": 14, "region": -32767},
            5: {"name": "Unknown", "player_id": 5, "x": 196, "y": 12, "region": 65535},
        }
        names = {outdoor_region: "Native field", 32769: "Native cave"}
        with patch.object(self.plugin.phBot, "get_zone_name", side_effect=names.get):
            observed = self.plugin.social_snapshot(me, party, {})["party"]
            indoors = self.plugin.social_snapshot({**me, "region": -32767}, party, {})["party"]
        rows = {row["name"]: row for row in observed}
        self.assertEqual(rows["Bard"]["position"]["region"], outdoor_region)
        self.assertEqual(rows["Bard"]["zone"], "Native field")
        self.assertEqual(rows["Bard"]["distance"], 5.0)
        self.assertEqual(rows["Same spot"]["distance"], 0.0)
        self.assertIsNone(rows["Unspawned"]["position"])
        self.assertNotIn("zone", rows["Unspawned"])
        self.assertNotIn("distance", rows["Unspawned"])
        self.assertEqual(rows["Cave"]["position"]["region"], 32769)
        self.assertEqual(rows["Cave"]["zone"], "Native cave")
        self.assertNotIn("distance", rows["Cave"])
        self.assertEqual(rows["Unknown"]["position"]["region"], 65535)
        self.assertNotIn("zone", rows["Unknown"])
        indoors = {row["name"]: row for row in indoors}
        self.assertEqual(indoors["Cave"]["distance"], 5.0)
        self.assertIsNone(indoors["Bard"]["position"]["region"])
        self.assertNotIn("zone", indoors["Bard"])
        self.assertNotIn("distance", indoors["Bard"])

    def test_guild_locations_use_native_regions_once_and_keep_unknown_states(self):
        me = dict(self.plugin.get_character_data(), guild="Fixture")
        members = {
            1: {"name": "Blade", "region": -32767, "online": 1},
            2: {"name": "Cleric", "region": 32769, "online": True},
            3: {"name": "Bard", "region": 25000, "online": True},
            4: {"name": "Mage", "region": 25001, "online": False},
            5: {"name": "Warrior", "region": 0, "online": True},
        }
        zone_names = {32769: "Donwhang Stone Cave"}
        with patch.object(self.plugin.phBot, "get_guild", create=True, return_value=members), \
             patch.object(self.plugin.phBot, "get_zone_name", side_effect=zone_names.get) as lookup:
            observed = self.plugin.social_snapshot(me, {}, {})["guild"]
        by_name = {row["name"]: row for row in observed}
        self.assertEqual(by_name["Blade"]["zone"], "Donwhang Stone Cave")
        self.assertEqual(by_name["Blade"]["region"], 32769)
        self.assertEqual(by_name["Cleric"]["zone"], "Donwhang Stone Cave")
        self.assertEqual(by_name["Bard"]["region"], 25000)
        self.assertNotIn("zone", by_name["Bard"])
        self.assertIsNone(by_name["Mage"]["region"])
        self.assertNotIn("zone", by_name["Mage"])
        self.assertIsNone(by_name["Warrior"]["region"])
        self.assertEqual([call.args for call in lookup.call_args_list], [(-32767,), (32769,), (25000,)])

    def test_players_observation_projects_available_gear_and_distinguishes_party_fallback(self):
        me = {"name": "Blade", "x": 5, "y": -5, "region": -17}
        gear = {"name": "Fixture ring", "model": 14, "level": 32, "degree": 5, "plus": 0,
                "instance_id": 505, "servername": "NATIVE_ITEM"}
        native = {
            1: {"name": "Blade", "items": [gear]},
            2: {"name": "Visitor", "guild": "Fixture guild", "level": 32,
                "region": 65519, "x": 10, "y": -3, "items": [gear] * 36, "grant": "Unsent"},
            3: {"name": "Second", "items": []},
            "4": {"name": "Ignored", "items": [gear]},
        }
        party = {
            1: {"name": "Bard", "player_id": 31, "level": 32, "guild": "Fixture guild",
                "region": 65519, "x": 8, "y": -3, "items": [gear]},
            2: {"name": "Unspawned", "player_id": 0, "region": -17, "x": 8, "y": -3},
            3: {"name": "Different region", "player_id": 32, "region": -16, "x": 8, "y": -3},
            4: {"name": "Distant", "player_id": 33, "region": -17, "x": 80, "y": -5},
        }
        with patch.object(self.plugin.phBot, "get_players", create=True, return_value=native) as read:
            observation = self.plugin.players_observation(me, party)
            self.assertEqual(observation["source"], "nearby")
            empty, visitor = observation["rows"]
            self.assertEqual(empty["gear"], [])
            self.assertEqual(visitor["position"], {"region": 65519, "x": 10, "y": -3})
            self.assertEqual(visitor["gear"], [{
                "name": "Fixture ring", "model": 14, "level": 32, "degree": 5, "plus": 0,
            }] * 32)
            self.assertNotIn("grant", visitor)
            self.assertNotIn("player_id", visitor)

            read.return_value = None
            self.assertEqual(self.plugin.players_observation(me, party), {"source": "party", "rows": [{
                "name": "Bard", "level": 32, "guild": "Fixture guild", "gear": None,
                "position": {"region": 65519, "x": 8, "y": -3},
            }]})
            self.assertIsNone(self.plugin.players_observation(me, None))
            read.return_value = {}
            self.assertEqual(self.plugin.players_observation(me, {}), {"source": "nearby", "rows": []})
            self.assertEqual(self.plugin.players_observation(me, party)["source"], "party")

    def test_map_monsters_publish_model_and_level_without_native_spawn_instance_ids(self):
        objects = {
            1: {"name": "Wolf", "region": -32761, "x": 3.0, "y": 4.0, "model": 171},
            2: {"name": "Wolf", "region": -32761, "x": 6.0, "y": 0.0, "model": 171},
            3: {"name": "Bear", "region": -32761, "x": 5.0, "y": 0.0, "z": -4.0, "model": 172, "level": 20},
            4: {"name": "Cat", "region": -32761, "x": 7.0, "y": 0.0, "level": True},
        }
        with patch.object(self.plugin.phBot, "get_monster", create=True, return_value={"level": 31}) as lookup:
            observed = self.plugin.map_markers(objects, {"x": 0, "y": 0}, monsters=True)
            lookup.assert_called_once_with(171)
        self.assertEqual(observed[0], {"name": "Wolf", "region": 32775, "x": 3.0, "y": 4.0, "model": 171, "level": 31})
        self.assertEqual([marker.get("level") for marker in observed], [31, 31, 20, None])
        self.assertEqual(observed[2]["z"], -4.0)
        self.assertNotIn("model", observed[3])
        self.assertTrue(all("id" not in marker for marker in observed))
        self.assertTrue(all("level" not in marker for marker in self.plugin.map_markers(objects, {})))
        for native, known in [({}, True), (None, None)]:
            with patch.object(self.plugin, "get_monsters", return_value=native):
                nearby = {}
                self.plugin.collect(self.plugin.get_character_data(), nearby=nearby)
                self.assertEqual(nearby.get("monster_models"), known)

    def test_map_ground_drops_use_native_instance_fields_without_publishing_pick_ids(self):
        me = self.plugin.get_character_data()
        drop = {"name": "Fixture bow", "region": -17, "x": 7.0, "y": -5.0}
        rows = {
            56720: {**drop, "model": 4188, "blue": True, "plus": 0, "can_pick": False,
                    "servername": "ITEM_MODEL_FIXTURE", "unknown": "private"},
            56721: {**drop, "model": 4188, "blue": False, "plus": 3, "can_pick": True},
            56722: {**drop, "model": 0, "blue": 1, "plus": -1, "can_pick": "true"},
        }
        with patch.object(self.plugin.phBot, "get_drops", create=True, return_value=rows) as read:
            nearby = {}
            self.plugin.collect(me, nearby=nearby)
            position = {**drop, "region": 65519}
            self.assertEqual(nearby["drops"], [
                {**position, "model": 4188, "blue": True, "plus": 0, "can_pick": False},
                {**position, "model": 4188, "blue": False, "plus": 3, "can_pick": True},
                position,
            ])
            read.return_value = {}
            self.plugin.collect(me, nearby=nearby)
            self.assertEqual(nearby["drops"], [])
            read.return_value = None
            self.plugin.collect(me, nearby=nearby)
            self.assertIsNone(nearby["drops"])

    def test_map_projects_spawned_party_and_native_players_separately(self):
        me = dict(self.plugin.get_character_data(), region=-17, x=5, y=-5)
        self.plugin.get_party.return_value = {
            1: {"name": "Blade", "player_id": 1, "x": 5, "y": -5},
            2: {"name": "Bard", "player_id": 2, "x": 8, "y": -3},
            3: {"name": "Waiting", "player_id": 0, "x": 8, "y": -3},
            4: {"name": "Missing position", "player_id": 4, "x": 0, "y": 0},
        }
        native_players = {
            1: {"name": "Blade", "x": 5, "y": -5},
            2: {"name": "bard", "x": 8, "y": -3},
            3: {"name": "Visitor", "x": 7, "y": 2, "region": -17, "guild": "Unsent", "items": []},
            4: {"name": "Different region", "x": 9, "y": 2, "region": -16},
            5: {"name": "Unplaced", "x": float("nan"), "y": 2},
            6: {"name": "Invalid region", "x": 8, "y": 1, "region": "12"},
            "7": {"name": "Invalid ID", "x": 8, "y": 1},
        }
        nearby, social = {}, {}
        with patch.object(self.plugin.phBot, "get_players", create=True, return_value=native_players) as read:
            report = self.plugin.collect(me, nearby=nearby, social=social)
            read.assert_called_once_with()
        self.assertNotIn("players", report)
        self.assertNotIn("party", report)
        self.assertEqual(social["players"]["source"], "nearby")
        self.assertEqual(nearby["party"], [{"name":"Bard", "x":8, "y":-3, "region":65519}])
        self.assertEqual(nearby["players"], [
            {"name":"Visitor", "x":7, "y":2, "region":65519},
            {"name":"Different region", "x":9, "y":2, "region":65520},
        ])
        with patch.object(self.plugin, "post") as post:
            self.plugin.publish(self.config, report, {}, nearby=nearby)
        envelope = {key:report[key] for key in ("server", "name", "at")}
        post.assert_any_call(self.config, dict(envelope, layers=nearby), "map",
                             hashlib.sha256(self.token.encode()).digest())
        self.assertEqual(self.plugin.map_actor_layers(me, {}, {}), {"party": [], "players": []})
        self.assertEqual(self.plugin.map_actor_layers(me, {}, None), {"party": [], "players": None})
        self.assertEqual(self.plugin.map_actor_layers(dict(me, region=None), {}, {}),
                         {"party": None, "players": None})

    def test_map_places_spawned_actors_across_verified_outdoor_sections(self):
        me = dict(self.plugin.get_character_data(), region=25000, x=6527.9, y=1095)
        party = {
            1: {"name": "Scout", "player_id": 2, "x": 6528, "y": 1095},
            2: {"name": "Unspawned", "player_id": 0, "x": 6529, "y": 1095},
        }
        players = {
            2: {"name": "Scout", "x": 6528, "y": 1095},
            3: {"name": "Visitor", "x": 6529, "y": 1095},
            4: {"name": "Native region", "region": -17, "x": 6529, "y": 1095},
        }
        layers = self.plugin.map_actor_layers(me, party, players)
        self.assertEqual(layers["party"], [{"name": "Scout", "region": 25001, "x": 6528, "y": 1095}])
        self.assertEqual(layers["players"], [
            {"name": "Visitor", "region": 25001, "x": 6529, "y": 1095},
            {"name": "Native region", "region": 65519, "x": 6529, "y": 1095},
        ])

    def test_taxi_projection_uses_passenger_names_and_keeps_optional_states(self):
        native = {
            "Guest": {"remaining": 0, "party": True, "exchanging": False, "level": 50,
                      "dead": False, "player_id": 10, "party_id": 5, "x": 100, "y": 100},
            "Waiting": {"name": "NotTheKey", "remaining": -1, "party": False, "exchanging": True},
        }
        expected = [
            {"name": "Guest", "remaining": 0, "party": True, "exchanging": False, "level": 50, "dead": False},
            {"name": "Waiting", "remaining": -1, "party": False, "exchanging": True, "level": None, "dead": None},
        ]
        self.assertEqual(self.plugin.taxi_passengers(native), expected)
        self.assertEqual(self.plugin.taxi_passengers({}), [])
        self.assertIsNone(self.plugin.taxi_passengers(None))
        self.assertIsNone(self.plugin.taxi_passengers({"invalid": 1}))
        with patch.object(self.plugin.phBot, "get_taxi", create=True, return_value=native):
            self.assertEqual(self.plugin.social_snapshot({"name": "Blade", "guild": ""}, {})["taxi"], expected)

    def test_live_taxi_sends_native_time_and_state_changes_between_full_reports(self):
        plugin = self.plugin
        me = plugin.get_character_data()
        scope = plugin.event_scope(self.config, "Legion", "Blade", me["account_id"])
        plugin.last_confirmed_game_frame = plugin.active_game_frame = (scope, 50)
        publisher = self.scripted_measurement_publisher()
        guest = {"remaining": 70, "party": True, "exchanging": False, "player_id": 25110}
        with patch.object(plugin.phBot, "get_taxi", create=True, return_value={"Guest": guest}) as source, \
             patch.object(publisher, "publish_inventory"), patch.object(plugin.threading, "Thread") as thread:
            thread.return_value.is_alive.return_value = False
            publisher.tick(self.config, 1)
            first = thread.call_args.kwargs["args"][1]["taxi"]["rows"][0]
            self.assertEqual(first["remaining"], 70)
            self.assertNotIn("player_id", first)
            publisher.tick(self.config, 2)
            thread.assert_called_once()
            guest.update(remaining=190, exchanging=True)
            publisher.tick(self.config, 3)
            paid = thread.call_args.kwargs["args"][1]
            self.assertEqual(paid["at"], 50)
            self.assertEqual(paid["taxi"]["rows"][0]["remaining"], 190)
            self.assertTrue(paid["taxi"]["rows"][0]["exchanging"])
            guest.update(remaining=-1, party=False, exchanging=False)
            publisher.tick(self.config, 4)
            expired = thread.call_args.kwargs["args"][1]["taxi"]["rows"][0]
            self.assertEqual(expired["remaining"], -1)
            self.assertFalse(expired["party"])
            source.return_value = {}
            publisher.tick(self.config, 5)
            self.assertEqual(thread.call_args.kwargs["args"][1]["taxi"], {"rows": []})
            source.return_value = None
            publisher.tick(self.config, 6)
            self.assertEqual(thread.call_args.kwargs["args"][1]["taxi"], {"rows": None})

    def test_social_upload_uses_the_accepted_report_and_refreshes_unchanged_rosters(self):
        data = self.plugin.collect(self.plugin.get_character_data())
        observed = {"party": [], "guild": None, "guild_union": None, "academy": None}
        with patch.object(self.plugin,"post") as post, patch.object(self.plugin.time,"monotonic",return_value=100) as clock:
            self.plugin.publish(self.config,data,{},social=observed)
            self.plugin.publish(self.config,{**data,"at":data["at"]+20},{},social=observed)
            clock.return_value = 161
            self.plugin.publish(self.config,{**data,"at":data["at"]+60},{},social=observed)
        social = [call.args for call in post.call_args_list if len(call.args) > 2 and call.args[2] == "social"]
        self.assertEqual([call[1]["at"] for call in social], [data["at"],data["at"]+60])
        self.assertEqual(social[0][1]["game_session"],data["game_session"])
        self.assertEqual(social[0][3],hashlib.sha256(self.token.encode()).digest())

    def test_gold_merchant_requires_proximity_goods_and_a_continuous_location(self):
        me = dict(self.plugin.get_character_data(), region=-2, x=100, y=200)
        npcs = {
            1: {"region": 65534, "x": 101, "y": 200, "model": 10},
            2: {"region": -2, "x": 104, "y": 200, "model": 20},
            3: {"region": -1, "x": 100, "y": 200, "model": 30},
            4: {"region": -2, "x": 125, "y": 200, "model": 40},
        }
        with patch.object(self.plugin.phBot, "get_npc_goods", create=True,
                          side_effect=lambda model: {0: {0: {"model": 5}}} if model == 20 else {}):
            first = self.plugin.gold_merchant(npcs, me)
            self.assertRegex(first, r"^[a-f0-9]{32}$")
            self.assertEqual(first, self.plugin.gold_merchant(npcs, me))
            with patch.object(self.plugin.phBot, "get_npcs", create=True, return_value=npcs):
                self.assertEqual(self.plugin.collect(me, nearby={})["gold_merchant"], first)
            self.assertIsNone(self.plugin.gold_merchant(npcs, dict(me, trading=True)))
            self.assertIsNone(self.plugin.gold_merchant(npcs, dict(me, x=200)))
            self.assertIsNone(self.plugin.gold_merchant({k: v for k, v in npcs.items() if k != 2}, me))
            self.plugin.teleported()
            self.assertNotEqual(first, self.plugin.gold_merchant(npcs, me))
            second = self.plugin.gold_merchant(npcs, me)
            self.plugin.joined_game()
            self.assertNotEqual(second, self.plugin.gold_merchant(npcs, me))

    def chat_opt_in(self):
        scope = {"server": "Legion", "name": "Blade"}
        config = {**self.config, "chat_characters": [{**scope, "key_file": "chat-fixture"}]}
        self.plugin.CONFIG.write_text(json.dumps(config))
        key = bytes(range(32))
        key_path = self.root / "chat-fixture"
        key_path.write_text("sroster-chat-v1." + self.plugin.chat_b64(key), encoding="ascii")
        report = self.plugin.collect(self.plugin.get_character_data())
        self.plugin.observe_game_frame(config, report)
        return config, key, key_path, report

    @unittest.skipUnless(sys.platform == "win32", "Requires Windows CNG")
    def test_windows_chat_cipher_matches_aes_256_gcm_and_authenticates_messages(self):
        cipher = self.plugin.WindowsChatCipher(bytes(32))
        nonce, plain = bytes(12), bytes(16)
        expected = bytes.fromhex("cea7403d4d606b6e074ec5d3baf39d18d0d1c8a799996bf0265b98b5d48ab919")
        self.assertEqual(cipher.encrypt(nonce, plain, b""), expected)
        self.assertEqual(cipher.decrypt(nonce, expected, b""), plain)

        nonce = bytes(range(12))
        aad = b"sroster-chat-v1\nreceived\nfixture"
        sealed = cipher.encrypt(nonce, b"synthetic message", aad)
        self.assertEqual(cipher.decrypt(nonce, sealed, aad), b"synthetic message")
        with self.assertRaises(ValueError):
            cipher.decrypt(nonce, sealed, aad + b"changed")

    def test_chat_capture_seals_received_text_and_retries_without_reencrypting(self):
        from uuid import uuid4

        try:
            from cryptography.exceptions import InvalidTag
            from cryptography.hazmat.primitives.ciphers.aead import AESGCM
        except ImportError:
            self.skipTest("Install the optional cryptography package for the chat interoperability test")

        config, key, key_path, report = self.chat_opt_in()
        chat = self.plugin.chat_capture
        binding, replacement = str(uuid4()), str(uuid4())
        retry = True
        expected_binding = binding

        def receiver(cfg, data, route="report", expected_credential=None):
            if route == "chat/binding":
                return {"binding": expected_binding}
            if route == "chat/messages" and retry:
                raise OSError("fixture network outage")
            return None

        with patch.object(self.plugin, "post", side_effect=receiver) as post:
            self.plugin.handle_chat(2, "Fixture", "before pairing")
            self.assertFalse(chat.packets)
            self.plugin.publish(config, report, {}, log_source=(None, self.plugin.game_epoch))
            anchor = chat.report
            chat.transfer(anchor)
            self.assertEqual(post.call_args.args[1], {
                "target": {"server": "Legion", "name": "Blade", "at": report["at"]},
                "key_id": hashlib.sha256(key).hexdigest(),
            })
            self.assertEqual(post.call_args.kwargs["expected_credential"], chat.report.session[0][-1])
            contact, text = "Fixture 송", "A synthetic private message"
            self.plugin.handle_chat(2, contact, text)
            self.plugin.handle_chat(2, None, "A party message with no sender")
            self.assertEqual(len(chat.packets), 2)
            first, second = chat.packets
            self.assertNotEqual(first["nonce"], second["nonce"])
            self.assertNotIn(text, json.dumps(list(chat.packets)))
            additional = f"sroster-chat-v1\nreceived\n{binding}\n{first['id']}\n{first['at']}".encode()
            nonce = base64.urlsafe_b64decode(first["nonce"])
            sealed = base64.urlsafe_b64decode(first["ciphertext"] + "=" * (-len(first["ciphertext"]) % 4))
            self.assertEqual(json.loads(AESGCM(key).decrypt(nonce, sealed, additional)),
                             {"type": 2, "sender": contact, "text": text})
            with self.assertRaises(InvalidTag):
                AESGCM(key).decrypt(nonce, sealed, additional.replace(binding.encode(), replacement.encode()))
            chat.transfer(anchor)
            failed_batch = post.call_args.args[1]
            self.assertEqual(list(chat.packets), [first, second])
            retry = False
            chat.transfer(anchor)
            self.assertEqual(post.call_args.args[1], failed_batch)
            self.assertFalse(chat.packets)
            for value in (text, contact, self.plugin.chat_b64(key)):
                self.assertNotIn(value, repr(post.call_args_list))

            self.plugin.handle_chat(2, contact, "queued before local rotation")
            key_path.write_text("sroster-chat-v1." + self.plugin.chat_b64(bytes(reversed(key))), encoding="ascii")
            expected_binding = replacement
            chat.transfer(anchor)
            self.assertEqual(chat.pairing.binding, replacement)
            self.assertFalse(chat.packets)
            self.assertEqual(post.call_args.args[2], "chat/binding")
            self.plugin.joined_game()
            self.plugin.handle_chat(2, contact, "after loss of the old session")
            self.assertIsNone(chat.report)
            self.assertFalse(chat.packets)

    def test_message_arrivals_respect_opt_out_and_are_game_scoped_metadata_only(self):
        plugin = self.plugin
        me = plugin.get_character_data.return_value
        me["locale"] = 22
        plugin.CONFIG.write_text(json.dumps({**self.config, "message_alert_characters": []}))
        plugin.handle_chat(2, "OtherName", "private text")
        self.assertFalse(plugin.event_buffer)
        config = self.config
        plugin.CONFIG.write_text(json.dumps(config))
        plugin.handle_chat(4, "OtherName", "party text")
        plugin.handle_chat(2, "blade", "echoed text")
        plugin.handle_chat(3, None, " ")
        me["locale"] = 18
        plugin.handle_chat(3, None, "unqualified channel")
        self.assertFalse(plugin.event_buffer)
        me["locale"] = 22
        plugin.handle_chat(2, "OtherName", "private text")
        plugin.handle_chat(3, "GmName", "gm text")
        report = plugin.collect(me)
        with patch.object(plugin, "post") as post:
            plugin.publish_events(config, report)
            batch = post.call_args.args[1]
        self.assertEqual([event["kind"] for event in batch["events"]], ["private_message", "gm_message"])
        for event in batch["events"]:
            self.assertEqual(set(event), {"id", "kind", "at", "message_session"})
            self.assertEqual(event["message_session"], report["game_session"])
        for value in ("OtherName", "GmName", "private text", "gm text"):
            self.assertNotIn(value, repr(batch))
        self.assertFalse(plugin.chat_capture.packets)

    def test_chat_key_in_the_standard_folder_enables_supported_channels_after_pairing(self):
        plugin = self.plugin
        target = self.config["characters"][0]
        key = self.root / "SrosterChat" / "Legion" / "Blade.key"
        self.assertIsNone(plugin.chat_key_file(self.config, target))
        key.parent.mkdir(parents=True)
        key.touch()
        self.assertEqual(plugin.chat_key_file(self.config, target), key)
        self.assertEqual(plugin.configured_chat_sends(self.config, target), list(plugin.CHAT_SEND_METHODS))
        self.assertIsNone(plugin.chat_key_file(dict(self.config, chat_characters=[]), target))
        self.assertIsNone(plugin.chat_key_file(dict(self.config, characters=[]), target))
        self.assertIsNone(plugin.chat_key_file({}, {"server": "..", "name": "Blade"}))

    def test_chat_requires_opt_in_and_a_working_crypto_provider(self):
        config, _, _, report = self.chat_opt_in()
        chat = self.plugin.chat_capture
        target = {field: report[field] for field in ("server", "name", "at")}
        stale_session = (self.plugin.active_game_frame[0], self.plugin.game_epoch + 1)
        chat.accept_report(config, target, stale_session)
        self.assertIsNone(chat.report)
        chat.accept_report(config, target, self.plugin.chat_session())
        with patch.object(self.plugin, "chat_cipher", side_effect=ImportError("provider unavailable")), \
             patch.object(self.plugin, "post") as post:
            chat.transfer(chat.report)
            post.assert_not_called()
        self.plugin.handle_chat(2, None, "client-only fixture")
        self.assertFalse(chat.packets)
        self.assertIsNone(chat.pairing)
        self.plugin.CONFIG.write_text(json.dumps(self.config))
        chat.tick(self.config, time.monotonic())
        self.assertIsNone(chat.report)

    def test_outgoing_chat_dispatches_once_and_rechecks_live_channel_scope(self):
        import sys
        from uuid import uuid4

        try:
            from cryptography.hazmat.primitives.ciphers.aead import AESGCM
        except ImportError:
            self.skipTest("Install optional cryptography to exercise sealed outgoing chat")
        config, key, key_path, report = self.chat_opt_in()
        config["chat_characters"][0]["send_channels"] = ["private", "party", "gm"]
        self.plugin.CONFIG.write_text(json.dumps(config))
        chat = self.plugin.chat_capture
        target = {field: report[field] for field in ("server", "name", "at")}
        binding = str(uuid4())
        session = report["game_session"]
        chat.accept_report(config, target, self.plugin.chat_session())
        native = ModuleType("phBotChat")
        native.Private = MagicMock(return_value=True)
        native.Party = MagicMock(return_value=True)
        native.Guild = MagicMock(return_value=True)
        native.Notice = MagicMock(return_value=True)
        body = {"channel": "private", "target": "FixtureRecipient", "text": "Fixture message"}

        def envelope(values, *, sealed_for=session):
            id = str(uuid4())
            nonce = os.urandom(12)
            aad = f"sroster-chat-v1\nsend\n{binding}\n{id}\n{sealed_for}".encode()
            sealed = AESGCM(key).encrypt(nonce, json.dumps(values).encode(), aad)
            return {"id": id, "binding": binding, "session": session, "expires": int(time.time()) + 40,
                    "nonce": self.plugin.chat_b64(nonce), "ciphertext": self.plugin.chat_b64(sealed),
                    "authorize_dispatch": True}

        claimed = envelope(body)
        supports_authorization = False
        permit_unavailable = False

        def reply(_config, _payload, route, **_auth):
            if route == "chat/binding":
                return {"binding": binding, "authorize_dispatch": True} if supports_authorization else {"binding": binding}
            if route == "chat/send/next":
                return {"message": claimed}
            if route.endswith("/authorize") and permit_unavailable:
                raise OSError("permit unavailable")
            return None

        with patch.dict(sys.modules, phBotChat=native), \
             patch.object(self.plugin, "post", side_effect=reply) as post, \
             patch.object(self.plugin.threading, "Thread") as ack:
            before = {}
            chat.advertise_send(config, self.plugin.get_character_data(), before)
            self.assertFalse(before)
            chat.transfer(chat.report)
            capabilities = {}
            chat.advertise_send(config, self.plugin.get_character_data(), capabilities)
            self.assertEqual(capabilities, {})
            self.assertEqual([call.args[2] for call in post.call_args_list], ["chat/binding"])
            self.assertIsNotNone(chat.pairing)

            supports_authorization = True
            chat.accept_report(config, target, self.plugin.chat_session())
            chat.transfer(chat.report)
            chat.advertise_send(config, self.plugin.get_character_data(), capabilities)
            self.assertEqual(capabilities, {"chat_send_binding": binding, "chat_send_channels": ["private", "party"],
                                            "chat_send_authorization": True})
            self.assertEqual(post.call_args_list[-2].args[1], {
                "target": target, "binding": binding, "session": session, "authorize_dispatch": True,
            })
            self.assertEqual(post.call_args.args[1], {
                "server": "Legion", "name": "Blade", "binding": binding, "session": session,
            })
            self.assertEqual(post.call_args.args[2], "chat/send/" + claimed["id"] + "/authorize")
            chat.dispatch_send()
            chat.dispatch_send()
            native.Private.assert_called_once_with("FixtureRecipient", "Fixture message")
            args = ack.call_args.kwargs["args"]
            self.assertIs(args[-1], True)
            self.plugin.acknowledge_chat_send(*args)
            self.assertEqual(post.call_args.args[1], {
                "server": "Legion", "name": "Blade", "binding": binding, "session": session, "success": True,
            })
            self.assertNotIn("Fixture message", repr(post.call_args_list))
            self.assertNotIn("FixtureRecipient", repr(post.call_args_list))

            claimed = envelope(body)
            permit_unavailable = True
            chat.transfer(chat.report)
            self.assertTrue(chat.pending_send.empty())
            self.assertIsNotNone(chat.pairing)
            permit_unavailable = False
            claimed = envelope(body)
            with patch.object(self.plugin.time, "monotonic", return_value=100.0):
                chat.transfer(chat.report)
            self.assertFalse(chat.pending_send.empty())
            with patch.object(self.plugin.time, "monotonic", return_value=100.0 + self.plugin.CHAT_AUTHORIZATION_SECONDS):
                chat.dispatch_send()
            self.assertEqual(native.Private.call_count, 1)

            claimed = envelope({**body, "channel": "guild", "target": None})
            chat.transfer(chat.report)
            chat.dispatch_send()
            self.assertIs(ack.call_args.kwargs["args"][-1], False)
            claimed = envelope(body, sealed_for="f" * 32)
            chat.transfer(chat.report)
            chat.dispatch_send()
            self.assertIs(ack.call_args.kwargs["args"][-1], False)
            claimed = envelope(body)
            chat.transfer(chat.report)
            key_path.write_text("invalid key", encoding="ascii")
            chat.dispatch_send()
            self.assertEqual(native.Private.call_count, 1)
            native.Guild.assert_not_called()
            native.Notice.assert_not_called()

    @unittest.skipUnless(os.environ.get("SROSTER_TEST_API"), "set SROSTER_TEST_API to the built Axum binary")
    def test_native_snapshot_and_containers_reach_axum(self):
        db_path = self.root / "test.db"
        with socket.socket() as bind:
            bind.bind(("127.0.0.1", 0))
            port = bind.getsockname()[1]
        env = {"PATH": os.environ.get("PATH", ""), "SROSTER_BIND": f"127.0.0.1:{port}", "SROSTER_DB": str(db_path)}
        server = subprocess.Popen([os.environ["SROSTER_TEST_API"]], env=env, stdout=subprocess.DEVNULL)
        def cleanup():
            server.terminate()
            server.wait(timeout=8)
        self.addCleanup(cleanup)
        origin = f"http://127.0.0.1:{port}"
        for _ in range(100):
            try:
                with urllib.request.urlopen(origin + "/healthz", timeout=1): break
            except OSError:
                if server.poll() is not None: self.fail("Axum exited during startup")
                time.sleep(0.03)
        else: self.fail("Local API did not become ready")
        db = sqlite3.connect(db_path)
        self.addCleanup(db.close)
        with db:
            db.execute("INSERT INTO sroster_player (id,issuer,subject,display_name,friend_code) VALUES(1,'fixture','owner','Owner','owner')")
            db.execute("INSERT INTO sroster_installation (name,credential_digest,created_at,owner_id) VALUES ('fixture',?,CURRENT_TIMESTAMP,1)",
                       [hashlib.sha256(self.token.encode()).hexdigest()])
        self.plugin.get_profile.return_value = ""
        captures, nearby = {}, {}
        data = self.plugin.collect(self.plugin.get_character_data(), captures, nearby)
        for route, body in (("report", data), ("map", {**{k:data[k] for k in ("server","name","at")}, "layers":nearby}), ("containers", {"name":data["name"], "server":data["server"], "at":data["at"], "containers":captures})):
            req = urllib.request.Request(origin + "/v1/" + route, json.dumps(body).encode(),
                {"Content-Type":"application/json","Authorization":"Bearer " + self.token})
            with urllib.request.urlopen(req, timeout=3) as response:
                self.assertEqual(response.status,204)
        latest, number = db.execute("SELECT c.latest,a.number FROM sroster_character c JOIN sroster_gameaccount a ON a.id=c.account_id").fetchone()
        layers = json.loads(db.execute("SELECT layers FROM map_frames").fetchone()[0])
        self.assertEqual(layers, {"npcs":None, "drops":None, "party":[], "players":None,
                                  "monster_models": True,
                                  "monsters":[{"name":"Wolf","region":65519,"x":10,"y":20}]})
        self.assertEqual(json.loads(latest)["profile"],"")
        self.assertEqual(json.loads(latest)["pick_radius"],30)
        self.assertEqual(number,17)
        self.assertEqual(json.loads(latest)["camp_region"],65519)
        self.assertNotIn("game_account_id",json.loads(latest))
        self.assertEqual(json.loads(latest)["inventory"], [
            {"slot":13,"name":"HP potion","quantity":19,"model":8,"code":"ITEM_ETC_HP_POTION_01"},
        ])
        self.assertEqual(db.execute("SELECT count(*) FROM inventory_containers").fetchone()[0], 7)
        self.assertEqual(db.execute("SELECT contents FROM inventory_containers WHERE kind='job_equipment'").fetchone(), (None,))

        with db:
            db.execute("INSERT INTO alert_preferences(player,revision,in_app,shared,kinds) VALUES(1,1,1,0,?)",
                       [json.dumps(["game_disconnect","back_in_game","hunter","thief"])])
        def post_events(cfg, body, route, expected_credential):
            self.assertEqual(expected_credential, hashlib.sha256(self.token.encode()).digest())
            req = urllib.request.Request(origin + "/v1/" + route, json.dumps(body).encode(),
                {"Content-Type":"application/json","Authorization":"Bearer " + self.token})
            with urllib.request.urlopen(req, timeout=3) as response:
                self.assertEqual(response.status,204)
        with patch.object(self.plugin, "post", side_effect=post_events):
            self.plugin.observe_game_frame(self.config,data)
            self.plugin.handle_event(1, "Fixture trader")
            self.plugin.handle_event(2, "Fixture thief")
            self.plugin.publish_events(self.config,data)
            self.plugin.disconnected()
            self.plugin.disconnected()
            self.plugin.publish_events(self.config)
            self.plugin.connected()
            self.plugin.joined_game()
            previous_at = data["at"]
            data = self.plugin.collect(self.plugin.get_character_data())
            data["at"] = max(data["at"], previous_at + 1)
            self.plugin.observe_game_frame(self.config,data)
            post_events(self.config, data, "report", hashlib.sha256(self.token.encode()).digest())
            self.plugin.publish_events(self.config,data)
        self.assertEqual(db.execute("SELECT kind,count(*) FROM gameplay_alerts GROUP BY kind ORDER BY kind").fetchall(),
                         [("back_in_game",1),("game_disconnect",1),("hunter",1),("thief",1)])

        log_dir = self.root / "Log"
        log_dir.mkdir()
        native_log = log_dir / "Legion_Blade_Log.txt"
        native_log.write_bytes(b"")
        # Deliver through the plugin's ordinary report post with a local fixture transport.
        def local_post(cfg, payload, route="report", expected_credential=None):
            post_events(cfg, payload, route, expected_credential)
        with patch.object(self.plugin, "CONFIG", self.root / "Config" / "Sroster.json"), patch.object(self.plugin, "post", side_effect=local_post):
            self.plugin.CONFIG.parent.mkdir()
            (self.plugin.CONFIG.parent / "credential").write_text(self.token)
            payload = {**data, "at":data["at"]+20, "gold":1000, "bank_gold":700}
            self.plugin.publish(self.config, payload, {}, log_source=(str(log_dir),1))
            with native_log.open("ab") as stream:
                stream.write(b"[12:01:00] Storage: Storing [100] gold\r\n[12:01:01] Picked 50 gold\n")
            next_report = {**payload, "at":payload["at"]+20, "gold":870,"bank_gold":800}
            self.plugin.publish(self.config, next_report, {},log_source=(str(log_dir),1))
            self.assertEqual(self.plugin.outcome, "sent")
            self.assertEqual(db.execute("SELECT amount FROM character_events WHERE kind='storage_deposit'").fetchall(),[(100,)])
            self.plugin.send(self.config, next_report, hashlib.sha256(self.token.encode()).digest())
            self.assertEqual(db.execute("SELECT amount,balance FROM gold_pickups").fetchall(), [(50, 870)])
            public_fields=json.loads(db.execute("SELECT latest FROM sroster_character").fetchone()[0])
            self.assertNotIn("storage_deposit",public_fields)
            self.assertNotIn("gold_pickup", public_fields)

    def test_storage_acknowledgements_use_one_vSRO_report_window_and_confirmed_guild_balance(self):
        plugin = self.plugin
        scope = plugin.event_scope(self.config, "Legion", "Blade", 17)
        session = (scope, plugin.game_epoch)
        next_session = (scope, plugin.game_epoch + 1)
        capture = plugin.GoldStorageMoves()
        observed = {"observed": True, "gold": 100}
        report = {"at": 10, "guild": "Native guild"}
        with patch.object(plugin, "gold_storage_moves", capture):
            plugin.active_game_frame = (scope, 10)
            self.assertIsNone(capture.sample(session, report, plugin.VSRO, observed))
            self.assertTrue(plugin.handle_joymax(0xB035, b"\x01\x20"))
            self.assertTrue(plugin.handle_joymax(0xB034, b"\x00\x20"))
            self.assertTrue(plugin.handle_joymax(0xB034, b"\x01"))
            self.assertTrue(plugin.handle_joymax(0xB034, b"\x01\x20unread"))
            self.assertEqual(capture.sample(session, dict(report, at=30), plugin.VSRO, dict(observed, gold=130)),
                             {"from_at": 10, "kinds": ["guild_storage_deposit"], "guild_change": 30})
            plugin.handle_joymax(0xB034, b"\x01\x21")
            self.assertEqual(capture.sample(session, dict(report, at=50), plugin.VSRO, {"gold": 100}),
                             {"from_at": 30, "kinds": ["guild_storage_withdrawal"]})
            plugin.handle_joymax(0xB034, b"\x01\x0b")
            plugin.handle_joymax(0xB034, b"\x01\x0c")
            self.assertEqual(capture.sample(session, dict(report, at=70), plugin.VSRO, observed),
                             {"from_at": 50, "kinds": ["storage_deposit", "storage_withdrawal"]})
            plugin.handle_joymax(0xB034, b"\x01\x0c")
            self.assertIsNone(capture.sample(next_session, dict(report, at=90), plugin.VSRO, observed))
            capture.capture(next_session, b"\x01\x0b")
            self.assertIsNone(capture.sample(next_session, dict(report, at=185), plugin.VSRO, observed))
            capture.capture(next_session, b"\x01\x0b")
            self.assertIsNone(capture.sample(next_session, dict(report, at=205), 18, observed))

    def test_native_storage_receipts_keep_distinct_amounts_and_the_accepted_login(self):
        plugin = self.plugin
        scope = plugin.event_scope(self.config, "Legion", "Blade", 17)
        session = (scope, plugin.game_epoch)
        capture = plugin.GoldStorageMoves()
        at = int(time.time())
        opened = {"at": at, "guild": "Native guild"}
        capture.sample(session, opened, plugin.VSRO, None)
        plugin.active_game_frame = (scope, at)
        with patch.object(plugin, "gold_storage_moves", capture), patch.object(plugin.time, "time", return_value=at+2):
            for code, amount in [(0x0C, 90), (0x0C, 10), (0x0B, 15), (0x20, 44), (0x21, 11)]:
                self.assertTrue(plugin.handle_joymax(0xB034, bytes((1, code)) + struct.pack("<Q", amount)))
            for packet in (b"\x01\x20", b"\x02\x21"+struct.pack("<Q", 7),
                           b"\x01\x20"+struct.pack("<Q", 7)+b"\x00", b"\x01\x20"+bytes(8)):
                self.assertTrue(plugin.handle_joymax(0xB034, packet))
            # A newer local sample protects a callback arriving after its wallet read.
            plugin.active_game_frame = (scope, at + 2)
            plugin.handle_joymax(0xB034, b"\x01\x20"+struct.pack("<Q", 8))
        report = {"at": at + 2, "game_session": plugin.game_session_id(plugin.game_epoch)}
        sample = plugin.sample_wallet_events(scope, report, "storage_transfer")
        expected = [("storage_deposit", 90), ("storage_deposit", 10), ("storage_withdrawal", 15),
                    ("guild_storage_deposit", 44), ("guild_storage_withdrawal", 11)]
        self.assertEqual([(row["movement"], row["amount"]) for row in sample], expected)
        self.assertEqual(len({row["id"] for row in sample}), len(expected))
        self.assertTrue(all(row["at"] == at+2 and row["from_at"] == at for row in sample))
        self.assertEqual(plugin.sample_wallet_events(scope, report, "storage_transfer"), sample)
        with patch.object(plugin, "post") as post:
            plugin.publish_events(self.config, {**report, "storage_transfer_events": sample}, scope)
            post.assert_not_called()
        later = plugin.sample_wallet_events(scope, {**report, "at": at+20}, "storage_transfer")
        self.assertEqual([row["amount"] for row in later], [8])
        self.assertEqual(plugin.sample_wallet_events(scope, {**report, "at": at+20,
            "game_session": plugin.game_session_id(plugin.game_epoch+1)}, "storage_transfer"), [])

    def test_native_stall_sale_uses_only_owned_listings_and_exact_server_gold(self):
        plugin = self.plugin
        scope = plugin.event_scope(self.config, "Legion", "Blade", 17)
        session = (scope, plugin.game_epoch)
        config = dict(self.config, stall_sale_characters=self.config["characters"])
        me = dict(plugin.get_character_data(), player_id=123)
        plugin.active_game_frame = (scope, int(time.time()))
        stock = b"\x02" + bytes(4) + (731).to_bytes(4, "little") + b"\x03\x00"
        stock += b"\x0e\x03\x00" + (100).to_bytes(8, "little") + b"\xff"
        add = b"\x01\x02\x00\x00" + stock
        price = b"\x01\x01\x02\x03\x00" + (101).to_bytes(8, "little") + bytes(2)
        buyer = "Alıcı".encode("cp1254")
        sold = b"\x03\x02" + len(buyer).to_bytes(2, "little") + buyer + b"\xff"
        with patch.object(plugin.phBot, "get_item", return_value={"tid1": 3, "tid2": 1, "name": "Native item"}, create=True), \
             patch.object(plugin.phBot, "get_encoding", return_value="cp1254", create=True):
            self.assertFalse(plugin.stall_sales.sample(session, config, me, 18))
            self.assertTrue(plugin.handle_joymax(0xB0B1, b"\x01"))
            self.assertTrue(plugin.stall_sales.sample(session, config, me, plugin.VSRO))
            plugin.handle_joymax(0x30B7, sold)  # Opened before the active observation.
            self.assertFalse(plugin.event_buffer)
            plugin.handle_joymax(0xB0B1, b"\x01")
            plugin.handle_joymax(0xB0BA, add)
            plugin.handle_joymax(0xB0BA, price)
            plugin.handle_joymax(0x30B9, (456).to_bytes(4, "little") + bytes(2))
            plugin.handle_joymax(0x30B7, sold[:-1])
            self.assertFalse(plugin.event_buffer)
            plugin.handle_joymax(0xB0BA, add)
            plugin.handle_joymax(0xB0BA, price)
            self.assertTrue(plugin.handle_joymax(0x30B7, sold))
            plugin.handle_joymax(0x30B7, sold)
            self.assertEqual(len(plugin.event_buffer), 1)
            target, event, _ = plugin.event_buffer[0]
            self.assertEqual(target, scope)
            self.assertEqual(event["sale_session"], plugin.game_session_id(plugin.game_epoch))
            self.assertEqual(event["balance_from_at"], plugin.active_game_frame[1])
            self.assertEqual(event["stall_sale"], {"slot": 2, "buyer": "Alıcı", "listing": {
                "model": 731, "name": "Native item", "quantity": 3, "total_gold": 101}})
            prior_report = {"at": event["at"] - 1, "game_session": event["sale_session"]}
            self.assertEqual(plugin.sample_stall_sales(scope, prior_report), [])
            closing = dict(prior_report, at=event["at"])
            self.assertEqual(plugin.sample_stall_sales(scope, closing),
                             [{key: value for key, value in event.items() if key != "kind"}])
            self.assertEqual(plugin.sample_stall_sales(scope, dict(closing, game_session="old")), [])
            other_scope = plugin.event_scope(self.config, "Legion", "Bard", 17)
            self.assertEqual(plugin.sample_stall_sales(other_scope, closing), [])
            plugin.handle_joymax(0xB0BA, add)  # The server confirmed a refill of the sold slot.
            plugin.handle_joymax(0xB0BA, add[:-1])  # A truncated list invalidates the remembered price.
            plugin.handle_joymax(0x30B7, sold)
            self.assertEqual(plugin.event_buffer[-1][1]["stall_sale"], {"slot": 2, "buyer": "Alıcı", "listing": None})
            plugin.handle_joymax(0xB0BA, add)
            plugin.handle_joymax(0x30B9, (123).to_bytes(4, "little") + bytes(2))
            plugin.handle_joymax(0x30B7, sold)
            plugin.handle_joymax(0xB0B1, b"\x01")
            plugin.handle_joymax(0xB0BA, add)
            plugin.handle_joymax(0xB0B3, b"\x01visitor")
            plugin.handle_joymax(0x30B7, sold)
            self.assertEqual(len(plugin.event_buffer), 2)
            plugin.handle_joymax(0xB0B1, b"\x01")
            plugin.handle_joymax(0xB0BA, add)
            plugin.teleported()
            plugin.handle_joymax(0x30B7, sold)
            self.assertEqual(len(plugin.event_buffer), 2)
            plugin.handle_joymax(0xB0B1, b"\x01")
            plugin.joined_game()
            next_session = (scope, plugin.game_epoch)
            self.assertTrue(plugin.stall_sales.sample(next_session, config, me, plugin.VSRO))
            self.assertIsNone(plugin.stall_sales.capture(next_session, 0x30B7, sold))

    def test_stall_listing_decoder_rejects_unknown_records_and_checks_equipment_boundaries(self):
        plugin = self.plugin
        gear = b"\x01" + bytes(4) + (4108).to_bytes(4, "little") + bytes(13)
        gear += b"\x01" + bytes(8) + b"\x01\x01" + bytes(9) + b"\x02\x01" + bytes(9)
        gear += b"\x0d\x01\x00" + (10000).to_bytes(8, "little")
        stone = b"\x02" + bytes(4) + (900).to_bytes(4, "little") + b"\x01\x00\x0a"
        stone += b"\x0e\x01\x00" + bytes(8)
        native = {4108: {"tid1": 1, "name": "Native Blade"}, 900: {"tid1": 3, "tid2": 11, "tid3": 2}}
        with patch.object(plugin.phBot, "get_item", side_effect=native.get, create=True):
            self.assertEqual(plugin.stall_listing_rows(gear + stone + b"\xff"), {
                1: {"model": 4108, "name": "Native Blade", "quantity": 1, "total_gold": 10000, "tid1": 1, "tid2": None},
                2: {"model": 900, "name": None, "quantity": 1, "total_gold": 0, "tid1": 3, "tid2": 11},
            })
            self.assertIsNone(plugin.stall_listing_rows(gear + b"\xff\x00"))
            self.assertIsNone(plugin.stall_listing_rows(gear + gear + b"\xff"))
            self.assertIsNone(plugin.stall_listing_rows(gear[:1] + b"\x01" + gear[2:] + b"\xff"))
            self.assertIsNone(plugin.stall_listing_rows(gear[:5] + bytes(4) + gear[9:] + b"\xff"))

    def test_native_stall_stock_waits_for_open_and_withdraws_unknown_or_closed_state(self):
        plugin = self.plugin
        config = {**self.config, "stall_sale_characters": []}
        plugin.CONFIG.write_text(json.dumps(config))
        me = dict(plugin.get_character_data(), player_id=123, locale=plugin.VSRO)
        plugin.get_character_data.return_value = me
        scope = plugin.event_scope(config, "Legion", "Blade", 17)
        session = (scope, plugin.game_epoch)
        item = b"\x02" + bytes(4) + (731).to_bytes(4, "little") + b"\x03\x00"
        item += b"\x0e\x03\x00" + (101).to_bytes(8, "little")
        add = b"\x01\x02\x00\x00" + item + b"\xff"
        open_for_buyers = b"\x01\x05\x01\x00\x00"
        modifying = b"\x01\x05\x00\x00\x00"
        closed = {"open": False, "items": []}
        empty = {"open": True, "items": []}
        with patch.object(plugin.phBot, "get_item", return_value={"tid1": 3, "tid2": 1, "name": "Native item"}, create=True), \
             patch.object(plugin.phBot, "get_encoding", create=True) as encoding:
            self.assertIsNone(plugin.stall_sales.stock())
            plugin.handle_joymax(0xB0B1, b"\x01")  # Automatic stall before the first scheduled report.
            self.assertEqual(plugin.stall_sales.stock(), closed)
            plugin.handle_joymax(0xB0BA, add)
            self.assertEqual(plugin.stall_sales.stock(), closed)
            self.assertFalse(plugin.stall_sales.sample(session, config, me, plugin.VSRO))
            plugin.active_game_frame = (scope, int(time.time()))
            self.assertTrue(plugin.handle_joymax(0xB0BA, open_for_buyers))
            self.assertEqual(plugin.stall_sales.stock(), {"open": True, "items": [
                {"slot": 2, "model": 731, "name": "Native item", "quantity": 3,
                 "total_gold": 101, "tid1": 3, "tid2": 1}]})
            revision, frame = plugin.stall_sales.publisher_frame(config, "Legion")
            self.assertGreater(revision, 0)
            self.assertTrue(frame["stock"]["open"])
            plugin.handle_joymax(0xB0BA, modifying)
            self.assertEqual(plugin.stall_sales.stock(), closed)
            plugin.handle_joymax(0xB0BA, add[:-1])
            plugin.handle_joymax(0xB0BA, open_for_buyers)
            self.assertIsNone(plugin.stall_sales.stock())
            missing_revision, missing = plugin.stall_sales.publisher_frame(config, "Legion")
            self.assertGreater(missing_revision, revision)
            self.assertIsNone(missing["stock"])
            plugin.handle_joymax(0xB0BA, modifying)
            plugin.handle_joymax(0xB0BA, add)
            plugin.handle_joymax(0xB0BA, open_for_buyers)
            plugin.handle_joymax(0x30B7, b"\x03\x02\x05\x00Buyer\xff")
            self.assertEqual(plugin.stall_sales.stock(), empty)
            empty_revision, observed = plugin.stall_sales.publisher_frame(config, "Legion")
            self.assertGreater(empty_revision, missing_revision)
            self.assertEqual(observed["stock"], empty)
            self.assertFalse(plugin.event_buffer)
            encoding.assert_not_called()
            plugin.handle_joymax(0xB0B2, b"\x01")
            self.assertEqual(plugin.stall_sales.stock(), closed)
            plugin.joined_game()
            plugin.stall_sales.sample((scope, plugin.game_epoch), config, me, plugin.VSRO)
            self.assertIsNone(plugin.stall_sales.stock())

    def test_owned_stall_reports_exact_equipment_details_separately_from_stock_and_receipts(self):
        plugin = self.plugin
        config = self.config
        me = dict(plugin.get_character_data(), player_id=123, locale=plugin.VSRO)
        plugin.get_character_data.return_value = me
        scope = plugin.event_scope(config, "Legion", "Blade", 17)
        session = (scope, plugin.game_epoch)
        plugin.active_game_frame = (scope, int(time.time()))
        native = {"model": 731, "name": "Native blade", "servername": "ITEM_NATIVE_BLADE",
                  "tid1": 1, "tid2": 6, "level": 90, "max_stack": 1}
        catalog = plugin.ItemCatalog({(731, "ITEM_NATIVE_BLADE"): True}, {
            321: ("Strength", "Strength %1 Increase (+%2%)"),
        }, {})

        def listed_item(slot, bag_slot, magnitude, variance):
            item = struct.pack("<IIBQIBII", 0, 731, 7, variance, 83, 1, 321, magnitude)
            return bytes((slot,)) + item + b"\x01\0\x02\0" + struct.pack("<BHQ", bag_slot, 1, 100)

        one = listed_item(2, 13, 4, 31 << 30)
        two = listed_item(3, 14, 7, 0)
        open_for_buyers = b"\x01\x05\x01\x00\x00"
        with patch.object(plugin.phBot, "get_item", return_value=native, create=True), \
             patch.object(plugin, "read_item_catalog", return_value=catalog):
            self.assertTrue(plugin.stall_sales.sample(session, config, me, plugin.VSRO))
            plugin.handle_joymax(0xB0B1, b"\x01")
            plugin.handle_joymax(0xB0BA, b"\x01\x02\x00\x00" + one + two + b"\xff")
            self.assertEqual(plugin.stall_sales.stock_report(config, "Legion"), ({"open": False, "items": []}, []))
            plugin.handle_joymax(0xB0BA, open_for_buyers)
            stock, details = plugin.stall_sales.stock_report(config, "Legion")
            self.assertEqual(stock["items"], [
                {"slot": slot, "model": 731, "name": "Native blade", "tid1": 1, "tid2": 6,
                 "quantity": 1, "total_gold": 100} for slot in (2, 3)
            ])
            self.assertEqual(details[0], {
                "slot": 2, "model": 731, "plus": 7, "durability": 83, "code": "ITEM_NATIVE_BLADE",
                "facts": {"level": 90, "max_stack": 1, "rare": True},
                "roll_source": {"family": 6, "variance": 31 << 30, "blue_options": 1,
                                "blue_attributes": [{"id": 321, "label": "Strength 4 Increase"}]},
            })
            self.assertEqual(details[1]["roll_source"]["blue_attributes"], [{"id": 321, "label": "Strength 7 Increase"}])
            self.assertEqual(plugin.stall_listing_rows(one + b"\xff\0", visitor_tail=True)[2],
                             {key: value for key, value in stock["items"][0].items() if key != "slot"})

            plugin.handle_joymax(0xB0BA, b"\x01\x01\x02" + struct.pack("<HQH", 1, 105, 0))
            updated, unchanged_details = plugin.stall_sales.stock_report(config, "Legion")
            self.assertEqual(updated["items"][0]["total_gold"], 105)
            self.assertEqual(unchanged_details, details)
            plugin.handle_joymax(0x30B7, b"\x03\x02\x05\x00Buyer" + two + b"\xff")
            remaining, remaining_details = plugin.stall_sales.stock_report(config, "Legion")
            self.assertEqual(remaining["items"], [stock["items"][1]])
            self.assertEqual(remaining_details, [details[1]])
            self.assertEqual(plugin.event_buffer[-1][1]["stall_sale"], {
                "slot": 2, "buyer": "Buyer", "listing": {
                    "model": 731, "name": "Native blade", "quantity": 1, "total_gold": 105,
                },
            })
            plugin.handle_joymax(0xB0B2, b"\x01")
            self.assertEqual(plugin.stall_sales.stock_report(config, "Legion"), ({"open": False, "items": []}, []))

    def test_native_consignment_snapshots_follow_the_owner_and_apply_confirmed_changes(self):
        plugin = self.plugin
        config = dict(self.config, consignment_characters=self.config["characters"])
        plugin.CONFIG.write_text(json.dumps(config))
        me = dict(plugin.get_character_data(), locale=plugin.VSRO)
        plugin.get_character_data.return_value = me
        scope = plugin.event_scope(config, "Legion", "Blade", 17)
        session = (scope, plugin.game_epoch)
        observe = plugin.consignment
        listed = lambda listing, model, state, count, price: struct.pack(
            "<IBIIQQQI", listing, state, model, count, price, 5, 15, 1_800_000_000)
        update = lambda listing, model, state: b"\x01" + struct.pack("<IIBI", listing, model, state, 0)
        stock = b"\x01\x02" + listed(61, 731, 0, 5, 2**64 - 1) + listed(70, 999, 2, 0, 0)
        registration = b"\x01\x01" + struct.pack("<BBIIQQI", 13, 0, 82, 731, 5, 15, 1_800_000_001)
        settled = b"\x01\x01" + struct.pack("<I", 61)
        returned = b"\x01\x01" + struct.pack("<IBIIH", 82, 14, 0, 731, 1)
        item = {"name": "Native item", "tid1": 3, "tid2": 1}
        with patch.object(plugin.phBot, "get_item", side_effect={731: item}.get, create=True):
            self.assertIsNone(observe.snapshot())
            plugin.handle_joymax(0x350D, update(61, 731, 1))
            self.assertIsNone(observe.snapshot())
            self.assertTrue(plugin.handle_joymax(0xB50E, b"\x01\x00"))  # Before the first report.
            self.assertEqual(observe.snapshot()["items"], [])
            self.assertTrue(observe.sample(session, config, me, plugin.VSRO))
            plugin.active_game_frame = (scope, int(time.time()))
            plugin.handle_joymax(0xB50E, stock)
            revision, frame, details = observe.report()
            self.assertGreater(revision, 0)
            self.assertEqual(frame["game_session"], plugin.game_session_id(plugin.game_epoch))
            self.assertEqual(frame["items"], [
                {"id": 61, "model": 731, "name": "Native item", "quantity": 5, "price": str(2**64 - 1),
                 "state": 0, "expires_at": 1_800_000_000},
                {"id": 70, "model": 999, "name": None, "quantity": 0, "price": "0",
                 "state": 2, "expires_at": 1_800_000_000},
            ])
            plugin.handle_joymax(0xB50C, b"\x01\x00")  # Search results are never the owner list.
            plugin.handle_joymax(0xB50E, b"\x02\x0d\x70")
            self.assertEqual(observe.report(), (revision, frame, details))
            plugin.handle_joymax(0x350D, update(61, 731, 1))
            self.assertEqual(observe.snapshot()["items"][0]["state"], 1)
            plugin.handle_joymax(0x350D, update(70, 999, 255))
            plugin.handle_joymax(0xB508, registration)
            self.assertIsNone(observe.snapshot()["items"][1]["price"])
            self.assertIsNone(observe.snapshot()["items"][1]["quantity"])
            plugin.handle_joymax(0xB50B, settled)
            self.assertEqual([row["id"] for row in observe.snapshot()["items"]], [82])
            plugin.handle_joymax(0xB509, returned)
            self.assertEqual(observe.snapshot()["items"], [])

            plugin.handle_joymax(0xB508, registration)
            plugin.handle_joymax(0xB50E, b"\x01\x01" + listed(82, 731, 0, 3, 101))
            plugin.handle_joymax(0xB508, registration)  # A repeated acknowledgment preserves known fields.
            self.assertEqual(observe.snapshot()["items"][0]["price"], "101")
            previous_revision, _, _ = observe.report()
            plugin.handle_joymax(0xB509, returned[:-1])
            self.assertEqual(observe.report()[:2], (previous_revision + 1, None))

            plugin.handle_joymax(0xB50E, stock)
            plugin.handle_joymax(0x350D, update(61, 999, 1))
            self.assertIsNone(observe.snapshot())  # A model mismatch leaves the own-list unconfirmed.
            plugin.handle_joymax(0xB50E, stock[:-1])
            self.assertIsNone(observe.snapshot())
            plugin.handle_joymax(0xB50E, stock)
            plugin.joined_game()
            next_session = (scope, plugin.game_epoch)
            self.assertTrue(observe.sample(next_session, config, me, plugin.VSRO))
            observe.capture(session, 0xB50E, stock)
            self.assertIsNone(observe.snapshot())
            self.assertFalse(observe.sample(next_session, config, me, 18))
            self.assertIsNone(observe.snapshot())

    def test_native_consignment_quotes_require_a_matching_unambiguous_registration(self):
        plugin = self.plugin
        config = dict(self.config, consignment_characters=self.config["characters"])
        me = dict(plugin.get_character_data(), locale=plugin.VSRO)
        scope = plugin.event_scope(config, "Legion", "Blade", 17)
        plugin.active_game_frame = (scope, int(time.time()))
        observe = plugin.consignment
        session = (scope, plugin.game_epoch)
        self.assertTrue(observe.sample(session, config, me, plugin.VSRO))
        empty_list = b"\x01\x00"

        def request(slot=13, model=731, price=2**64 - 1, reserved=0):
            return struct.pack("<BBHHIIQ", 1, slot, 4, reserved, model, 5, price)

        def result(listing, slot=13, model=731):
            return b"\x01\x01" + struct.pack("<BBIIQQI", slot, 0, listing, model, 5, 15, 1_800_000_001)

        def fields(listing):
            row = next(item for item in observe.snapshot()["items"] if item["id"] == listing)
            return row["quantity"], row["price"]

        plugin.handle_joymax(0xB50E, empty_list)
        self.assertTrue(plugin.handle_silkroad(0x7508, request()))
        self.assertEqual(observe.snapshot()["items"], [])
        self.assertTrue(plugin.handle_joymax(0xB508, result(1)))
        self.assertEqual(fields(1), (4, str(2**64 - 1)))

        with patch.object(plugin.time, "monotonic", side_effect=[50, 50 + plugin.CONSIGNMENT_QUOTE_SECONDS]):
            plugin.handle_silkroad(0x7508, request())
            plugin.handle_joymax(0xB508, result(2))
        self.assertEqual(fields(2), (None, None))
        for listing, outgoing, reply in (
                (3, request(), result(3, slot=14)),
                (4, request(), result(4, model=999)),
                (5, request(reserved=1), result(5)),
                (6, request()[:-1], result(6))):
            with self.subTest(listing=listing):
                plugin.handle_silkroad(0x7508, outgoing)
                plugin.handle_joymax(0xB508, reply)
                self.assertEqual(fields(listing), (None, None))

        plugin.handle_silkroad(0x7508, request())
        plugin.handle_joymax(0xB50E, empty_list)
        plugin.handle_silkroad(0x7508, request(price=99))
        plugin.handle_joymax(0xB508, b"\x02\x00")
        plugin.handle_joymax(0xB508, result(7))
        self.assertEqual(fields(7), (None, None))
        plugin.handle_silkroad(0x7508, request(price=0))
        plugin.handle_joymax(0xB508, result(8))
        self.assertEqual(fields(8), (4, "0"))

        plugin.handle_silkroad(0x7508, request())
        plugin.joined_game()
        next_session = (scope, plugin.game_epoch)
        self.assertTrue(observe.sample(next_session, config, me, plugin.VSRO))
        plugin.handle_joymax(0xB50E, empty_list)
        plugin.handle_joymax(0xB508, result(9))
        self.assertEqual(fields(9), (None, None))
        full_row = struct.pack("<IBIIQQQI", 9, 0, 731, 8, 777, 5, 15, 1_800_000_001)
        plugin.handle_joymax(0xB50E, b"\x01\x01" + full_row)
        self.assertEqual(fields(9), (8, "777"))

    def test_consignment_transfers_preserve_unrelated_rolls_and_restore_returned_equipment(self):
        plugin = self.plugin
        me = dict(plugin.get_character_data(), model=1907, locale=plugin.VSRO)
        plugin.get_character_data.return_value = me
        scope = plugin.event_scope(self.config, "Legion", "Blade", 17)
        models = {
            731: {"name": "Native blade", "servername": "ITEM_NATIVE_BLADE", "tid1": 1, "tid2": 6},
            739: {"name": "Native potion", "tid1": 3, "tid2": 3},
        }

        def gear(variance):
            return (struct.pack("<IIBQIBII", 0, 731, 7, variance, 92, 1, 321, 4)
                    + b"\x01\x00\x02\x00")

        def registration(slot, listing, model=731):
            return struct.pack("<BBIIQQI", slot, 0, listing, model, 5, 15, 1_800_000_001)

        def returned(listing, slot, record):
            return struct.pack("<IB", listing, slot) + record

        def variances():
            return {slot: roll.variance for slot, roll in plugin.character_inventory.rolls.items()}

        def listings():
            return [row["id"] for row in plugin.consignment.snapshot()["items"]]

        with patch.object(plugin.phBot, "get_locale", return_value=plugin.VSRO, create=True), \
             patch.object(plugin.phBot, "get_item", side_effect=models.get, create=True):
            header = struct.pack("<II", 0, me["model"]) + bytes(52)
            bag = b"\x11\x04\x06" + gear(5) + b"\x0d" + gear(7) + b"\x0e" + gear(9) + b"\x10" + gear(11)
            plugin.handle_joymax(plugin.CHARACTER_DATA_BEGIN, b"")
            plugin.handle_joymax(plugin.CHARACTER_DATA_PART, header + bag + b"\x05\x00\x00")
            plugin.handle_joymax(plugin.CHARACTER_DATA_END, b"")
            plugin.active_game_frame = (scope, int(time.time()))
            plugin.consignment.sample((scope, plugin.game_epoch), self.config, me, plugin.VSRO)
            plugin.handle_joymax(plugin.CONSIGNMENT_LIST, b"\x01\x00")
            self.assertEqual(variances(), {6: 5, 13: 7, 14: 9, 16: 11})

            register = b"\x01\x02" + registration(13, 82) + registration(15, 83, 739)
            pickup = (b"\x01\x02" + returned(82, 14, gear(7))
                      + returned(83, 13, struct.pack("<IIH", 0, 739, 3)))
            plugin.handle_joymax(plugin.CONSIGNMENT_REGISTER, b"\x02\x00\x00")
            plugin.handle_joymax(plugin.CONSIGNMENT_RETURN, b"\x02\x00\x00")
            self.assertEqual(variances(), {6: 5, 13: 7, 14: 9, 16: 11})
            self.assertEqual(listings(), [])
            plugin.handle_joymax(plugin.CONSIGNMENT_REGISTER, register)
            self.assertEqual(variances(), {6: 5, 14: 9, 16: 11})
            self.assertEqual(listings(), [82, 83])
            plugin.handle_joymax(plugin.CONSIGNMENT_RETURN, pickup)
            self.assertEqual(variances(), {6: 5, 14: 7, 16: 11})
            self.assertEqual(plugin.character_inventory.rolls[14].blue_records, ((321, 4),))
            self.assertEqual(listings(), [])
            self.assertFalse(plugin.event_buffer)

            quotes = b"\x02" + b"".join(struct.pack("<BHHIIQ", slot, 1, 0, 731, 0, price)
                                        for slot, price in [(14, 42), (16, 99)])
            plugin.handle_silkroad(plugin.CONSIGNMENT_REGISTER_REQUEST, quotes)
            plugin.handle_joymax(plugin.CONSIGNMENT_REGISTER, b"\x01\x02" + registration(16, 84) + registration(14, 85))
            self.assertEqual(variances(), {6: 5})
            _, listed, details = plugin.consignment.report()
            self.assertEqual([row["price"] for row in listed["items"]], ["99", "42"])
            self.assertNotIn("registered_gear", listed["items"][0])
            self.assertEqual(details[0]["code"], "ITEM_NATIVE_BLADE")
            self.assertEqual([row["roll_source"]["variance"] for row in details], [11, 7])
            own_list = b"\x01\x03" + b"".join(struct.pack("<IBIIQQQI", listing, 0, 731, 1, price, 5, 15, 1_800_000_001)
                                                   for listing, price in [(84, 99), (85, 42), (87, 77)])
            plugin.handle_joymax(plugin.CONSIGNMENT_LIST, own_list)
            self.assertEqual(plugin.consignment.report()[2][0]["roll_source"]["variance"], 11)
            self.assertEqual(plugin.consignment.report()[2][1]["roll_source"]["variance"], 7)
            self.assertNotIn("roll_source", plugin.consignment.report()[2][2])
            plugin.handle_joymax(plugin.CONSIGNMENT_RETURN, b"\x01\x02" + returned(84, 16, gear(11)) + returned(85, 14, gear(7)))
            self.assertEqual(listings(), [87])
            self.assertEqual(variances(), {6: 5, 14: 7, 16: 11})

            plugin.consignment.reset()
            plugin.get_character_data.return_value = dict(me, account_id=18)
            plugin.handle_joymax(plugin.CONSIGNMENT_RETURN, b"\x01\x01" + returned(84, 14, gear(13)))
            plugin.get_character_data.return_value = dict(me, locale=plugin.ISRO)
            plugin.handle_joymax(plugin.CONSIGNMENT_REGISTER, b"\x01\x01" + registration(16, 84))
            self.assertEqual(variances(), {6: 5, 14: 7, 16: 11})

            plugin.get_character_data.return_value = me
            ambiguous = b"\x01\x02" + returned(85, 14, gear(17)) + returned(86, 14, gear(19))
            plugin.handle_joymax(plugin.CONSIGNMENT_RETURN, ambiguous)
            self.assertEqual(variances(), {6: 5, 16: 11})
            plugin.handle_joymax(plugin.CONSIGNMENT_RETURN, pickup[:-1])
            self.assertEqual(variances(), {6: 5})

    def test_consignment_purchase_uses_the_confirmed_bag_slot_and_native_item(self):
        plugin = self.plugin
        me = dict(plugin.get_character_data(), model=1907, locale=plugin.VSRO)
        plugin.get_character_data.return_value = me
        config = dict(self.config, item_watch_characters=self.config["characters"])
        plugin.CONFIG.write_text(json.dumps(config))
        plugin.active_config = config
        scope = plugin.event_scope(config, "Legion", "Blade", 17)
        models = {
            731: {"name": "Native blade", "servername": "ITEM_NATIVE_BLADE", "tid1": 1, "tid2": 6, "max_stack": 1},
            739: {"name": "Native potion", "tid1": 3, "tid2": 3},
        }

        def gear(variance, attributes=()):
            options = b"".join(struct.pack("<II", key, value) for key, value in attributes)
            return struct.pack("<IIBQIB", 0, 731, 7, variance, 92, len(attributes)) + options + b"\x01\x00\x02\x00"

        def receipt(listing, slot, record):
            return struct.pack("<BIB", 1, listing, slot) + record

        def receive_login():
            plugin.joined_game()
            plugin.active_game_frame = (scope, int(time.time()))
            header = struct.pack("<II", 0, me["model"]) + bytes(52)
            inventory = b"\x10\x03\x06" + gear(5) + b"\x0d" + gear(7) + b"\x0e" + gear(9) + b"\x05\x00\x00"
            plugin.handle_joymax(plugin.CHARACTER_DATA_BEGIN, b"")
            plugin.handle_joymax(plugin.CHARACTER_DATA_PART, header + inventory)
            plugin.handle_joymax(plugin.CHARACTER_DATA_END, b"")

        def receive(data):
            self.assertTrue(plugin.handle_joymax(plugin.CONSIGNMENT_BUY_RESULT, data))

        def variances():
            return {slot: roll.variance for slot, roll in plugin.character_inventory.rolls.items()}

        def receipts():
            return [(event["kind"], event["amount"], event["label"]) for _, event, _ in plugin.event_buffer]

        with patch.object(plugin.phBot, "get_locale", return_value=plugin.VSRO, create=True), \
             patch.object(plugin.phBot, "get_item", side_effect=models.get, create=True):
            receive_login()
            receive(b"\x02\x03\x05")
            self.assertEqual(variances(), {6: 5, 13: 7, 14: 9})
            self.assertEqual(receipts(), [])
            blade = receipt(85, 13, gear(23, ((321, 4),)))
            receive(blade)
            self.assertEqual(variances(), {6: 5, 13: 23, 14: 9})
            self.assertEqual(plugin.character_inventory.rolls[13].blue_records, ((321, 4),))
            self.assertEqual(receipts(), [("item_purchase", 731, "Native blade")])
            target, event, _ = plugin.event_buffer[0]
            self.assertEqual(target, scope)
            self.assertEqual(event["acquisition_session"], plugin.game_session_id(plugin.game_epoch))
            self.assertEqual(set(event), {"id", "at", "kind", "amount", "label", "acquisition_session"})

            receive(receipt(86, 13, struct.pack("<IIH", 0, 739, 2)))
            receive(blade)
            self.assertEqual(variances(), {6: 5, 14: 9})
            self.assertEqual(receipts(), [("item_purchase", 731, "Native blade"), ("item_purchase", 739, "Native potion")])
            receive(receipt(87, 14, gear(24) + b"\x00"))
            self.assertEqual(variances(), {6: 5})
            self.assertEqual(len(receipts()), 2)

            plugin.get_character_data.return_value = dict(me, account_id=18)
            receive(receipt(88, 13, gear(24)))
            self.assertEqual(len(receipts()), 2)
            plugin.get_character_data.return_value = dict(me, locale=plugin.ISRO)
            receive(receipt(88, 13, gear(24)))
            self.assertEqual(len(receipts()), 2)

            plugin.get_character_data.return_value = me
            receive_login()
            receive(blade)
            self.assertEqual(len(receipts()), 3)
            self.assertEqual(variances(), {6: 5, 13: 23, 14: 9})
            plugin.CONFIG.write_text(json.dumps(dict(config, item_watch_characters=[])))
            receive(receipt(90, 14, gear(44)))
            self.assertEqual(len(receipts()), 3)
            self.assertEqual(variances(), {6: 5, 13: 23, 14: 44})

    def test_npc_purchase_watch_uses_the_confirmed_bag_and_needs_no_client_request(self):
        plugin = self.plugin
        me = dict(plugin.get_character_data(), locale=plugin.VSRO)
        plugin.get_character_data.return_value = me
        config = dict(self.config, item_watch_characters=self.config["characters"])
        plugin.CONFIG.write_text(json.dumps(config))
        plugin.active_config = config
        scope = plugin.event_scope(config, "Legion", "Blade", 17)
        plugin.active_game_frame = (scope, int(time.time()))

        def bag(rows):
            items = [None] * 20
            for slot, model, name, quantity in rows:
                items[slot] = {"model": model, "name": name, "quantity": quantity}
            return {"size": len(items), "items": items}

        def bought(slots, quantity, unknown=0):
            return b"\x01\x08\x02\x00" + bytes((len(slots), *slots)) + struct.pack("<HI", quantity, unknown)

        def buyback(slot, tray, quantity):
            return b"\x01\x22" + struct.pack("<BBH", slot, tray, quantity)

        native = {731: {"name": "Native potion", "tid1": 3, "tid2": 3}}
        stock = bag([(13, 731, "Bag potion", 6), (14, 731, "Bag potion", 5), (15, 739, "Native scroll", 3)])
        plugin.get_inventory.return_value = bag([])
        with patch.object(plugin.phBot, "get_item", side_effect=native.get, create=True):
            self.assertTrue(plugin.handle_joymax(0xB034, bought((13, 14), 10)))
            plugin.shop_purchases.flush()
            self.assertFalse(plugin.event_buffer)
            plugin.get_inventory.return_value = bag([(13, 731, "Bag potion", 6), (14, 739, "Other model", 5)])
            plugin.shop_purchases.flush()
            self.assertFalse(plugin.event_buffer)
            plugin.get_inventory.return_value = bag([(13, 731, "Bag potion", 6), (14, 731, "Bag potion", 3)])
            plugin.shop_purchases.flush()
            self.assertFalse(plugin.event_buffer)
            plugin.handle_joymax(0xB034, buyback(15, 2, 3))
            plugin.get_inventory.return_value = stock
            plugin.shop_purchases.flush()
            plugin.shop_purchases.flush()
            self.assertEqual([(e["kind"], e["amount"], e["label"]) for _, e, _ in plugin.event_buffer], [
                ("item_purchase", 731, "Native potion"), ("item_purchase", 739, "Native scroll"),
            ])
            for target, event, _ in plugin.event_buffer:
                self.assertEqual(target, scope)
                self.assertEqual(event["acquisition_session"], plugin.game_session_id(plugin.game_epoch))

            for packet in (bought((13,), 6)[:-1], bought((13,), 6, unknown=1), bought((13, 13), 5),
                           bought((12,), 5), bought((13,), 0), bought((), 5), buyback(15, 255, 3), b"\x02\x08\x02"):
                plugin.handle_joymax(0xB034, packet)
                plugin.shop_purchases.flush()
            self.assertEqual(len(plugin.event_buffer), 2)

            with patch.object(plugin.time, "monotonic", return_value=100) as clock:
                plugin.handle_joymax(0xB034, bought((13,), 6))
                clock.return_value = 100 + plugin.SHOP_PURCHASE_READBACK_SECONDS
                plugin.shop_purchases.flush()
            for opcode, packet in ((0xB034, b"\x01\x07\x0d"), (0x3040, b""), (0xB0B4, b"\x01\x02")):
                plugin.handle_joymax(0xB034, bought((13,), 6))
                plugin.handle_joymax(opcode, packet)
                plugin.shop_purchases.flush()
            self.assertEqual(len(plugin.event_buffer), 2)

            def superseded_inventory():
                plugin.handle_joymax(0xB034, b"\x01\x07\x0d")
                return stock

            plugin.handle_joymax(0xB034, bought((13,), 6))
            with patch.object(plugin, "inventory_slots", side_effect=superseded_inventory):
                plugin.shop_purchases.flush()
            self.assertEqual(len(plugin.event_buffer), 2)
            plugin.handle_joymax(0xB034, bought((13,), 6))
            plugin.joined_game()
            plugin.active_game_frame = (scope, int(time.time()))
            plugin.shop_purchases.flush()
            plugin.handle_joymax(0xB034, bought((13,), 6))
            plugin.CONFIG.write_text(json.dumps({**self.config, "item_watch_characters": []}))
            plugin.shop_purchases.flush()
            self.assertEqual(len(plugin.event_buffer), 2)

    def test_token_and_item_mall_purchase_slots_use_their_own_native_layouts(self):
        plugin = self.plugin
        me = dict(plugin.get_character_data(), locale=plugin.VSRO)
        plugin.get_character_data.return_value = me
        config = dict(self.config, item_watch_characters=self.config["characters"])
        plugin.CONFIG.write_text(json.dumps(config))
        plugin.active_config = config
        scope = plugin.event_scope(config, "Legion", "Blade", 17)
        plugin.active_game_frame = (scope, int(time.time()))
        bag = [None] * 17
        bag[13] = {"model": 731, "name": "Native scroll", "quantity": 4}
        bag[14] = {"model": 739, "name": "Native item", "quantity": 1}
        bag[15] = {"model": 739, "name": "Native item", "quantity": 1}
        plugin.get_inventory.return_value = {"size": len(bag), "items": bag}

        def token_purchase(token_slot=16):
            return b"\x01\x2b\x02\x00\x01\x0d" + struct.pack("<HBBHI", 3, 1, token_slot, 0, 101)

        def mall_purchase(slots, rental, quantity=0):
            header = b"\x01\x18" + struct.pack("<HBBBB", 583, 0, 1, 2, len(slots))
            return header + bytes(slots) + struct.pack("<H", quantity) + rental

        rentals = bytes(4) + struct.pack("<I", 1) + bytes(10)
        with patch.object(plugin.phBot, "get_item", return_value=None, create=True):
            self.assertTrue(plugin.handle_joymax(0xB034, token_purchase()))
            self.assertTrue(plugin.handle_joymax(0xB034, mall_purchase((14, 15), rentals)))
            plugin.shop_purchases.flush()
            self.assertEqual([(e["kind"], e["amount"], e["label"]) for _, e, _ in plugin.event_buffer], [
                ("item_purchase", 731, "Native scroll"), ("item_purchase", 739, "Native item"),
            ])
            for packet in (token_purchase()[:-1], token_purchase(13), token_purchase(255),
                           mall_purchase((14, 15), rentals[:-1]), mall_purchase((14,), struct.pack("<I", 4)),
                           mall_purchase((14,), rentals), mall_purchase((14, 14), bytes(8)),
                           mall_purchase((14,), bytes(4), quantity=2)):
                plugin.handle_joymax(0xB034, packet)
                plugin.shop_purchases.flush()
            self.assertEqual(len(plugin.event_buffer), 2)

    def test_watched_stall_purchases_use_only_the_buyers_confirmed_slot(self):
        plugin = self.plugin
        me = dict(plugin.get_character_data(), locale=plugin.VSRO)
        plugin.get_character_data.return_value = me
        config = dict(self.config, item_watch_characters=self.config["characters"])
        plugin.CONFIG.write_text(json.dumps(config))
        plugin.active_config = config
        scope = plugin.event_scope(config, "Legion", "Blade", 17)
        plugin.active_game_frame = (scope, int(time.time()))

        def listing(slot, model):
            return struct.pack("<BIIHBHQ", slot, 0, model, 5, 13, 5, 615)

        def enter(stock, open_flag=1):
            return b"\x01" + struct.pack("<IHBB", 42, 0, open_flag, 4) + stock + b"\xff\x01" + struct.pack("<I", 70)

        def sold(slot, remainder):
            return b"\x03" + struct.pack("<BH", slot, 5) + b"Other" + remainder

        bought_slot_3 = b"\x01\x03"
        catalog = {731: {"name": "Native material", "tid1": 3, "tid2": 3},
                   739: {"name": "Native scroll", "tid1": 3, "tid2": 3}}
        with patch.object(plugin.phBot, "get_item", side_effect=catalog.get, create=True):
            plugin.handle_joymax(0xB0B4, bought_slot_3)
            plugin.handle_joymax(0xB0B3, enter(listing(2, 739) + listing(3, 731)))
            plugin.handle_joymax(0x30B7, sold(2, listing(3, 731) + b"\xff"))
            plugin.handle_joymax(0xB0B4, b"\x01\x02")
            plugin.handle_joymax(0xB0B4, b"\x02\x11\x3c")
            self.assertFalse(plugin.event_buffer)
            self.assertTrue(plugin.handle_joymax(0xB0B4, bought_slot_3))
            plugin.handle_joymax(0xB0B4, bought_slot_3)
            self.assertEqual(len(plugin.event_buffer), 1)
            target, event, _ = plugin.event_buffer[0]
            self.assertEqual(target, scope)
            self.assertEqual(event["acquisition_session"], plugin.game_session_id(plugin.game_epoch))
            self.assertEqual((event["kind"], event["label"], event["amount"]), ("item_purchase", "Native material", 731))

            plugin.handle_joymax(0xB0BA, b"\x01\x05\x00\x00\x00")
            plugin.handle_joymax(0xB0BA, b"\x01\x02\x00\x00" + listing(3, 739) + b"\xff")
            plugin.handle_joymax(0xB0BA, b"\x01\x05\x01\x00\x00")
            plugin.handle_joymax(0xB0B4, bought_slot_3)
            self.assertEqual([entry[1]["amount"] for entry in plugin.event_buffer], [731, 739])

            for slot_update in ((0xB0B3, enter(listing(3, 731))[:-1]), (0xB0B5, b"\x01"),
                                (0x30B9, struct.pack("<IH", 42, 0)), (0x30B7, sold(3, b"")),
                                (0x30B7, sold(3, listing(3, 739) + b"\xff")), (0xB0B4, b"\x01")):
                with self.subTest(opcode=slot_update[0], data=slot_update[1]):
                    plugin.handle_joymax(0xB0B3, enter(listing(3, 731)))
                    plugin.handle_joymax(*slot_update)
                    plugin.handle_joymax(0xB0B4, bought_slot_3)
                    self.assertEqual(len(plugin.event_buffer), 2)

            plugin.handle_joymax(0xB0B3, enter(listing(3, 731), open_flag=0))
            plugin.handle_joymax(0xB0B4, bought_slot_3)
            plugin.handle_joymax(0xB0B3, enter(listing(3, 731)))
            plugin.joined_game()
            plugin.active_game_frame = (scope, int(time.time()))
            plugin.handle_joymax(0xB0B4, bought_slot_3)
            self.assertEqual(len(plugin.event_buffer), 2)

    def test_watched_pickups_require_a_supported_inventory_result_and_destination(self):
        plugin = self.plugin
        me = dict(plugin.get_character_data(), locale=plugin.VSRO)
        plugin.get_character_data.return_value = me
        config = dict(self.config, item_watch_characters=self.config["characters"])
        plugin.CONFIG.write_text(json.dumps(config))
        plugin.active_config = config
        scope = plugin.event_scope(config, "Legion", "Blade", 17)
        plugin.active_game_frame = (scope, int(time.time()))
        catalog = {
            731: {"name": "Native material", "tid1": 3, "tid2": 3},
            739: {"name": "Native companion", "tid1": 2, "tid2": 1, "tid3": 2},
            740: {"name": "Native gear", "tid1": 1, "tid2": 3},
        }
        stack = struct.pack("<IIH", 0, 731, 7)
        companion = struct.pack("<IIB", 0, 739, 1)
        gear = struct.pack("<II", 0, 740) + bytes(14) + b"\x01\x00\x02\x00"
        pick_pet, transport, other = (struct.pack("<I", uid) for uid in (57, 58, 59))
        with patch.object(plugin.phBot, "get_item", side_effect=catalog.get, create=True), \
             patch.object(plugin.phBot, "get_pets", return_value={57: {"type": "pick"}, 58: {"type": "transport"}}, create=True):
            for packet in (b"\x01\x06\x0d" + stack, b"\x01\x11" + pick_pet + b"\x00" + stack,
                           b"\x01\x1c" + other + b"\x0e" + companion):
                self.assertTrue(plugin.handle_joymax(0xB034, packet))
            self.assertEqual([(event["kind"], event["amount"], event["label"]) for _, event, _ in plugin.event_buffer], [
                ("item_pickup", 731, "Native material"), ("item_pickup", 731, "Native material"),
                ("item_pickup", 739, "Native companion"),
            ])
            self.assertEqual(len({event["id"] for _, event, _ in plugin.event_buffer}), 3)
            for target, event, _ in plugin.event_buffer:
                self.assertEqual(target, scope)
                self.assertEqual(event["acquisition_session"], plugin.game_session_id(plugin.game_epoch))

            for packet in (b"\x02\x06\x0d" + stack, b"\x01\x06\xfe" + bytes(4),
                           b"\x01\x06\x0c" + stack, b"\x01\x06\x0d" + stack[:-1],
                           b"\x01\x06\x0d" + stack + b"\x00", b"\x01\x06\x0d" + gear,
                           b"\x01\x11" + transport + b"\x00" + stack, b"\x01\x11" + other + b"\x00" + stack,
                           b"\x01\x1c" + bytes(4) + b"\x0d" + stack, b"\x01\x1a" + pick_pet + b"\x00\x0d"):
                self.assertTrue(plugin.handle_joymax(0xB034, packet))
            self.assertEqual(len(plugin.event_buffer), 3)
            plugin.get_character_data.return_value = dict(me, account_id=18)
            plugin.handle_joymax(0xB034, b"\x01\x06\x0d" + stack)
            plugin.get_character_data.return_value = me
            plugin.CONFIG.write_text(json.dumps({**self.config, "item_watch_characters": []}))
            plugin.handle_joymax(0xB034, b"\x01\x06\x0d" + stack)
            self.assertEqual(len(plugin.event_buffer), 3)

    def test_trade_transports_use_the_current_native_catalog_and_distinct_model_ids(self):
        plugin = self.plugin
        catalog_path = self.root / "Legion.db3"
        with closing(sqlite3.connect(catalog_path)) as db:
            db.executescript("""
                CREATE TABLE items(id INTEGER PRIMARY KEY, servername TEXT, rare INTEGER,
                    tid1 INTEGER, tid2 INTEGER, tid3 INTEGER);
                INSERT INTO items VALUES (400,'ITEM_FIXTURE_TRADE_1',0,3,3,2),
                    (401,'ITEM_FIXTURE_TRADE_2',0,3,3,2),(402,'ITEM_FIXTURE_REGULAR_HORSE',0,3,3,1);
            """)
            db.commit()
        items = {
            model: dict(servername=code, name="Binek", tid1=3, tid2=3, tid3=2)
            for model, code in ((400, "ITEM_FIXTURE_TRADE_1"), (401, "ITEM_FIXTURE_TRADE_2"))
        }
        me = dict(plugin.get_character_data(), locale=plugin.VSRO)
        with patch.object(plugin.phBot, "get_locale", create=True, return_value=plugin.VSRO), \
             patch.object(plugin, "native_catalog_path", return_value=catalog_path), \
             patch.object(plugin.phBot, "get_item", create=True, side_effect=items.get):
            payload = plugin.collect(me, publisher_config=self.config)
            self.assertEqual(payload["trade_transport_choices"], [
                {"model": 400, "name": "Binek"}, {"model": 401, "name": "Binek"},
            ])
            plugin.item_models.clear()
            items[401]["servername"] = "ITEM_OTHER_SERVER"
            self.assertNotIn("trade_transport_choices", plugin.collect(me, publisher_config=self.config))
            with closing(sqlite3.connect(catalog_path)) as db:
                db.execute("DELETE FROM items WHERE tid3=2")
                db.commit()
            plugin.item_catalog_cache = None
            self.assertEqual(plugin.collect(me, publisher_config=self.config)["trade_transport_choices"], [])

    def test_blue_quality_uses_the_native_class_and_matching_catalog_revision(self):
        plugin = self.plugin
        catalog_path = self.root / "Legion.db3"
        code = "ITEM_EU_M_CLOTHES_12_CA_C"
        with closing(sqlite3.connect(catalog_path)) as db:
            db.executescript("""
                CREATE TABLE items(id INTEGER PRIMARY KEY, servername TEXT, rare INTEGER);
                CREATE TABLE magicoption(id INTEGER, display TEXT, line TEXT);
                INSERT INTO magicoption VALUES (73,'Str','Str %1 Increase (+%2%)'),
                    (91,'Durability','Durability %1% Increase (+%2%)');
            """)
            db.execute("INSERT INTO items VALUES (731,?,1)", [code])
            db.commit()
        quality = {
            "version": 1, "catalog_sha256": hashlib.sha256(catalog_path.read_bytes()).hexdigest(),
            "items": [[731, code, 10]],
            "options": [[73, "MATTR_STR", 14, 1, 10], [70, "MATTR_STR", 10, 1, 6],
                        [91, "MATTR_DUR", 10, 25, 25]],
            "seal_grades": [[731, code, "Seal of Moon"], [731, "WRONG", "Legend"]],
            "requirements": [[731, code, {"race":"european","gender":"male",
                "masteries":[{"id":514,"name":"Wizard","level":101},{"id":518,"name":"Cleric","level":0}]}],
                [731, "WRONG", {"race":"chinese","level":114}]],
        }
        manifest = catalog_path.with_suffix(".item-quality.json")

        def save():
            temp = manifest.with_suffix(".tmp")
            temp.write_text(json.dumps(quality))
            temp.replace(manifest)

        def label(option, value):
            catalog = plugin.read_item_catalog(self.config, "Legion")
            return plugin.native_magic_attributes(catalog, 731, code, [(option, value)])[0]["label"]

        with patch.object(plugin.phBot, "get_locale", create=True, return_value=plugin.VSRO), \
             patch.object(plugin, "native_catalog_path", return_value=catalog_path):
            self.assertEqual(label(73, 4), "Str 4 Increase")
            save()
            catalog = plugin.read_item_catalog(self.config, "Legion")
            self.assertEqual(plugin.item_facts(731, {}, code, catalog), {
                "rare": True, "seal_grade": "Seal of Moon", "degree":10,
                "requirements":{"race":"european","gender":"male","masteries":[{"id":514,"name":"Wizard","level":101}]},
            })
            self.assertEqual(plugin.item_facts(731, {}, "WRONG", catalog), {})
            self.assertEqual(label(73, 1), "Str 1 Increase (+0%)")
            self.assertEqual(label(73, 4), "Str 4 Increase (+60%)")
            self.assertEqual(label(73, 6), "Str 6 Increase (+100%)")
            self.assertEqual(label(73, 7), "Str 7 Increase")
            self.assertEqual(label(91, 25), "Durability 25% Increase (+0%)")
            quality["options"].append([74, "MATTR_STR", 10, 1, 8])
            save()
            self.assertEqual(label(73, 4), "Str 4 Increase")
            quality["options"].pop()
            quality["catalog_sha256"] = "0" * 64
            save()
            self.assertEqual(label(73, 4), "Str 4 Increase")
            self.assertEqual(plugin.item_facts(731, {}, code, plugin.read_item_catalog(self.config, "Legion")), {"rare": True})

    def test_equipment_pickup_options_require_one_matching_drop_callback(self):
        plugin = self.plugin
        plugin.get_character_data.return_value = dict(plugin.get_character_data(), locale=plugin.VSRO)
        catalog_path = self.root / "Legion.db3"
        with closing(sqlite3.connect(catalog_path)) as db:
            db.executescript("""
                CREATE TABLE items(id INTEGER PRIMARY KEY, servername TEXT, rare INTEGER, tid1 INTEGER, tid2 INTEGER, combat TEXT);
                INSERT INTO items VALUES (731,'ITEM_GEAR_731',0,1,6,NULL),(732,'OTHER_GEAR_732',1,1,6,NULL);
                CREATE TABLE magicoption(id INTEGER, display TEXT, line TEXT);
                INSERT INTO magicoption VALUES (321,'Str','Str %1 Increase (+%2%)'),
                    (322,'Durability','Durability %1% Increase (+%2%)'),
                    (323,'Luck','Luck %3');
            """)
            db.execute("UPDATE items SET combat=? WHERE id=731", [",".join(map(str, [100, 131, 200, 231] + [0] * 39))])
            db.commit()
        config = dict(self.config, item_watch_characters=self.config["characters"],
                      item_catalogs={"Legion": catalog_path.name})
        plugin.CONFIG.write_text(json.dumps(config))
        plugin.active_config = config
        scope = plugin.event_scope(config, "Legion", "Blade", 17)
        plugin.active_game_frame = (scope, int(time.time()))
        session = (scope, plugin.game_epoch)

        def gear(model, options, *, records=None, variance=0):
            # A socket is present even when there are zero magic options.
            return (struct.pack("<IIBQI", 0, model, 0, variance, 0) + bytes((options,))
                    + (records if records is not None else struct.pack("<II", 321, 5) * options)
                    + b"\x01\x01" + bytes(9) + b"\x02\x00")

        catalog = {model: {"name": f"Native gear {model}", "servername": f"ITEM_GEAR_{model}", "tid1": 1, "tid2": 6}
                   for model in range(731, 737)}
        with patch.object(plugin.phBot, "get_item", side_effect=catalog.get, create=True), \
             patch.object(plugin.phBot, "get_pets", return_value={57: {"type": "pick"}}, create=True), \
             patch.object(plugin.phBot, "get_locale", create=True, return_value=plugin.VSRO), \
             patch.object(plugin, "native_catalog_path", return_value=catalog_path), \
             patch.object(plugin.time, "monotonic", return_value=10) as clock:
            plugin.handle_event(6, "731")
            records = struct.pack("<8I", 321, 5, 322, 18, 323, 2, 999, 1)
            variance = (31 << 30) | (15 << 20) | 6
            plugin.handle_joymax(0xB034, b"\x01\x06\x0d" + gear(731, 4, records=records, variance=variance))
            plugin.handle_joymax(0xB034, b"\x01\x11" + struct.pack("<IB", 57, 0) + gear(732, 0))
            plugin.handle_event(5, "732")
            self.assertFalse(plugin.event_buffer)
            clock.return_value += plugin.DROP_PICKUP_QUIET_SECONDS
            plugin.drop_pickups.flush(session)
            self.assertEqual([(event["kind"], event["amount"], event["drop_pickup"])
                              for _, event, _ in plugin.event_buffer], [
                ("drop", 731, {"session": plugin.game_session_id(session[1]), "blue_options": 4}),
                ("rare_drop", 732, {"session": plugin.game_session_id(session[1]), "blue_options": 0}),
            ])
            self.assertEqual(plugin.event_buffer[0][1]["drop_attributes"], [
                {"id": 321, "label": "Str 5 Increase"}, {"id": 322, "label": "Durability 18% Increase"},
                {"id": 323, "label": "Luck"},
            ])
            self.assertNotIn("drop_attributes", plugin.event_buffer[1][1])
            self.assertEqual(plugin.event_buffer[0][1]["drop_variance"], variance)
            self.assertEqual(plugin.event_buffer[0][1]["drop_stat_values"], {"physical_attack": [115, 215]})
            self.assertEqual(plugin.event_buffer[1][1]["drop_variance"], 0)
            mismatched = plugin.inventory_pickup(b"\x01\x06\x0d" + gear(732, 1))
            observed = plugin.equipment_observation(mismatched)
            self.assertNotIn("blue_attributes", plugin.equipment_instance_source(observed, plugin.read_item_catalog(config, "Legion")))
            plugin.event_buffer.clear()

            plugin.handle_event(6, "733")
            plugin.handle_joymax(0xB034, b"\x01\x06\x0d" + gear(733, 1))
            plugin.handle_event(5, "733")
            plugin.handle_event(6, "734")
            plugin.handle_joymax(0xB034, b"\x01\x06\x0d" + gear(734, 1))
            plugin.handle_joymax(0xB034, b"\x01\x06\x0e" + gear(734, 2))
            plugin.handle_joymax(0xB034, b"\x01\x06\x0d" + gear(735, 2))
            clock.return_value += plugin.DROP_PICKUP_QUIET_SECONDS
            plugin.handle_event(6, "735")  # The earlier pickup has expired.
            plugin.handle_event(6, "736")
            plugin.handle_joymax(0xB034, b"\x01\x1c" + struct.pack("<IB", 99, 13) + gear(736, 1))
            plugin.joined_game()  # Discard native evidence across a relog.
            self.assertEqual([(event["kind"], event["amount"]) for _, event, _ in plugin.event_buffer], [
                ("drop", 733), ("rare_drop", 733), ("drop", 734), ("drop", 735), ("drop", 736),
            ])
            self.assertTrue(all("drop_pickup" not in event and "drop_attributes" not in event and "drop_variance" not in event
                                and "drop_stat_values" not in event
                                for _, event, _ in plugin.event_buffer))
            self.assertEqual(plugin.session_events["drops"], 7)
            self.assertEqual(plugin.session_events["rare_drops"], 2)

    def test_event_uploads_retry_enriched_drops_in_size_bounded_order(self):
        plugin = self.plugin
        at = int(time.time())
        scope = plugin.event_scope(self.config, "Legion", "Blade", 17)
        report = {"server": "Legion", "name": "Blade", "game_account_id": 17, "at": at}
        events = [dict(plugin.connection_event("drop"), at=at, amount=731,
                       drop_item={"source": "equipment", "tid1": 1},
                       drop_pickup={"session": plugin.game_session_id(plugin.game_epoch), "blue_options": 32},
                       drop_attributes=[{"id": option, "label": "増" * 120} for option in range(1, 33)])
                  for _ in range(30)]
        for event in events:
            plugin.buffer_event(scope, event)
        with patch.object(plugin, "post") as send:
            for _ in events:
                if not plugin.event_buffer:
                    break
                plugin.publish_events(self.config, report)
        self.assertFalse(plugin.event_buffer)
        self.assertGreater(send.call_count, 1)
        delivered = []
        for call in send.call_args_list:
            _, payload, route = call.args
            self.assertEqual(route, "events")
            self.assertLessEqual(len(plugin.payload_bytes(payload)), 128 * 1024)
            delivered.extend(payload["events"])
        self.assertEqual(delivered, events)

    def test_watched_trade_receipts_follow_only_a_completed_native_partner_offer(self):
        plugin = self.plugin
        me = dict(plugin.get_character_data(), locale=plugin.VSRO)
        plugin.get_character_data.return_value = me
        config = dict(self.config, item_watch_characters=self.config["characters"])
        plugin.CONFIG.write_text(json.dumps(config))
        plugin.active_config = config
        scope = plugin.event_scope(config, "Legion", "Blade", 17)
        plugin.active_game_frame = (scope, int(time.time()))
        accepted = b"\x01" + struct.pack("<I", 450)
        incoming = struct.pack("<I", 450)

        def offer(owner, *models):
            return struct.pack("<IB", owner, len(models)) + b"".join(
                struct.pack("<BIIH", index, 0, model, 3) for index, model in enumerate(models)
            )

        catalog = {
            731: {"name": "Native elixir", "tid1": 3, "tid2": 3},
            739: {"name": "Other item", "tid1": 3, "tid2": 3},
        }
        with patch.object(plugin.phBot, "get_item", side_effect=catalog.get, create=True):
            plugin.handle_joymax(0x308C, offer(450, 731))
            plugin.handle_joymax(0x3087, b"")
            self.assertFalse(plugin.event_buffer)

            plugin.handle_joymax(0xB081, accepted)
            plugin.handle_joymax(0x308C, offer(450, 739))
            plugin.handle_joymax(0x308C, offer(450, 731, 731))
            plugin.handle_joymax(0x308C, offer(999, 739))
            self.assertFalse(plugin.event_buffer)
            self.assertTrue(plugin.handle_joymax(0x3087, b""))
            plugin.handle_joymax(0x3087, b"")
            self.assertEqual(len(plugin.event_buffer), 1)
            target, event, _ = plugin.event_buffer[0]
            self.assertEqual(target, scope)
            self.assertEqual(event["acquisition_session"], plugin.game_session_id(plugin.game_epoch))
            self.assertEqual((event["kind"], event["label"], event["amount"]), ("item_trade", "Native elixir", 731))
            plugin.event_buffer.clear()

            for event_after_offer in ((0x3088, b"\x2c\x18"), (0xB084, b"\x01"), (0x3087, b"\x01"),
                                      (0x308C, offer(450, 731)[:-1]), (0x308C, offer(450))):
                with self.subTest(opcode=event_after_offer[0], data=event_after_offer[1]):
                    plugin.handle_joymax(0x3085, incoming)
                    plugin.handle_joymax(0x308C, offer(450, 731))
                    plugin.handle_joymax(*event_after_offer)
                    plugin.handle_joymax(0x3087, b"")
                    self.assertFalse(plugin.event_buffer)

            plugin.handle_joymax(0x3085, incoming)
            plugin.handle_joymax(0x308C, offer(450, 731))
            plugin.joined_game()
            plugin.active_game_frame = (scope, int(time.time()))
            plugin.handle_joymax(0x3087, b"")
            self.assertFalse(plugin.event_buffer)

            plugin.handle_joymax(0x3085, incoming)
            plugin.handle_joymax(0x308C, offer(450, 731))
            plugin.CONFIG.write_text(json.dumps({**self.config, "item_watch_characters": []}))
            plugin.handle_joymax(0x3087, b"")
            self.assertFalse(plugin.event_buffer)

    def test_completed_exchanges_keep_exact_gold_on_both_sides_without_an_item_watch(self):
        plugin = self.plugin
        config = dict(self.config, item_watch_characters=[])
        plugin.CONFIG.write_text(json.dumps(config))
        plugin.active_config = config
        plugin.get_character_data.return_value = dict(plugin.get_character_data(), locale=plugin.VSRO)
        at = int(time.time())
        scope = plugin.event_scope(config, "Legion", "Blade", 17)
        plugin.active_game_frame = (scope, at)
        partner = struct.pack("<I", 450)

        def receive(opcode, data):
            self.assertTrue(plugin.handle_joymax(opcode, data))

        def own(value):
            receive(0xB034, b"\x01\x0d" + struct.pack("<Q", value))

        def incoming(value):
            receive(0x3089, b"\x02" + struct.pack("<Q", value))
            receive(0x3086, b"")

        def finish():
            receive(0xB082, b"\x01")
            receive(0x3087, b"")

        receive(0xB081, b"\x01" + partner)
        own(400)
        own(300)
        incoming(120)
        finish()
        receive(0x3087, b"")
        receive(0x3085, partner)
        incoming(800)
        finish()
        receive(0x3085, partner)
        own(200)
        incoming(0)
        finish()

        for payload, ending in [
            (b"\x02", (0x3087, b"")),
            (b"\x02" + struct.pack("<Q", 15), (0x3088, b"\x2c\x18")),
            (b"\x02" + struct.pack("<Q", 2**53), (0x3087, b"")),
        ]:
            receive(0x3085, partner)
            receive(0x3089, payload)
            receive(0x3086, b"")
            receive(0xB082, b"\x01")
            receive(*ending)
        receive(0x3085, partner)
        incoming(10)
        own(10)
        finish()

        report = {"at": at + 10, "game_session": plugin.game_session_id(plugin.game_epoch)}
        receipts = plugin.sample_wallet_events(scope, report, "exchange_gold")
        self.assertEqual([row["amount"] for row in receipts], [-180, 800, -200])
        self.assertTrue(all(set(row) == {"id", "at", "session", "amount", "from_at"} for row in receipts))
        self.assertTrue(all(row["from_at"] == at for row in receipts))
        self.assertEqual(plugin.sample_wallet_events(scope, {**report, "at": at}, "exchange_gold"), [])
        self.assertEqual(plugin.sample_wallet_events(scope, report, "exchange_gold"), receipts)
        plugin.joined_game()
        plugin.active_game_frame = (scope, at + 2)
        receive(0x3087, b"")
        self.assertEqual(plugin.sample_wallet_events(scope, {**report, "game_session": plugin.game_session_id(plugin.game_epoch)}, "exchange_gold"), [])
        with patch.object(plugin, "post") as post:
            plugin.publish_events(config, report, scope)
            post.assert_not_called()
            plugin.publish_events(config, {**report, "gold_exchange_events": receipts}, scope)
            post.assert_not_called()
        self.assertFalse(plugin.event_buffer)

    def test_guild_invite_checks_native_authority_and_confirms_the_exact_new_member(self):
        plugin = self.plugin
        target = {"server": "Legion", "name": "Blade"}
        cfg = {**self.config, "command_characters": [{**target, "actions": ["invite_guild_member"]}]}
        me = {**plugin.get_character_data(), "guild": "Native Guild", "dead": False, "locale": plugin.VSRO,
              "region": 25500, "x": 200.0, "y": 300.0}
        plugin.get_character_data.return_value = me
        scope = plugin.event_scope(cfg, me["server"], me["name"], me["account_id"])
        session = (scope, plugin.game_epoch)
        plugin.active_game_frame = (scope, int(time.time()))
        profile = self.root / "Legion_Blade.Default.json"
        profile.write_text(json.dumps({"Guild":{"Invite All":False}}))
        roster = {576: {"name": "Blade", "authority": 0x09}, 577: {"name": "Existing member"}}
        players = {
            801: {"name": "Native Bard", "guild": ""},
            802: {"name": "Existing member"},
            803: {"name": "Other guild", "guild": "Foreign"},
            804: {"name": "Duplicate"},
            805: {"name": "duplicate"},
        }
        plugin.get_party.return_value = {
            111: {"name":"Party fallback","player_id":810,"region":25500,"x":218,"y":308},
            112: {"name":"Away","player_id":811,"region":25500,"x":2600,"y":300},
            113: {"name":"Wrong region","player_id":812,"region":25501,"x":218,"y":308},
            114: {"name":"Unknown region","player_id":813,"x":218,"y":308},
            115: {"name":"Old name","player_id":803,"region":25500,"x":218,"y":308},
        }
        with patch.object(plugin.phBot, "get_config_path", return_value=str(profile), create=True), \
             patch.object(plugin.phBot, "get_players", return_value=players, create=True) as get_players, \
             patch.object(plugin.phBot, "get_guild", return_value=roster, create=True), \
             patch.object(plugin.phBot, "inject_joymax", return_value=None, create=True) as inject, \
             patch.object(plugin.threading, "Thread") as thread:
            guild, choices = plugin.guild_invite.observation(cfg, me, session)
            self.assertEqual(guild, "Native Guild")
            self.assertEqual({name: choice[0] for name, choice in choices.items()},
                             {"Native Bard": 801, "Party fallback": 810})
            get_players.return_value = None
            party_only = plugin.guild_invite.observation(cfg, me, session)[1]
            self.assertIn("Party fallback", party_only)
            self.assertNotIn("Native Bard", party_only)
            get_players.return_value = players
            command = {"id":"fixture-receipt","expires":int(time.time())+60,"_local_session":session,
                       "parameters":{"guild":guild,"player":"Native Bard","expected_revision":choices["Native Bard"][1]}}
            roster[576]["authority"] = 0x08
            self.assertFalse(plugin.guild_invite.start(cfg, target, me, command))
            roster[576]["authority"] = 0xFFFFFFFF
            profile.write_text(json.dumps({"Guild":{"Invite All":True}}))
            self.assertFalse(plugin.guild_invite.start(cfg, target, me, command))
            profile.write_text(json.dumps({"Guild":{"Invite All":False}}))
            players[901] = players.pop(801)
            self.assertFalse(plugin.guild_invite.start(cfg, target, me, command))
            players[801] = players.pop(901)
            inject.assert_not_called()
            self.assertIsNone(plugin.guild_invite.start(cfg, target, me, command))
            self.assertFalse(plugin.guild_invite.start(cfg, target, me, command))
            inject.assert_called_once_with(0x70F3, struct.pack("<I", 801), False)
            self.assertTrue(plugin.handle_joymax(0xB0F3, b"\x01"))
            roster[578] = {"name":"Unrelated join"}
            plugin.guild_invite.tick()
            thread.assert_not_called()
            roster[579] = {"name":"Native Bard"}
            plugin.guild_invite.tick()
            self.assertEqual(thread.call_args.kwargs["args"], (cfg, target, command["id"], True))
            self.assertEqual(thread.call_args.kwargs["kwargs"]["expected_credential"], scope[-1])
            self.assertNotIn("Native Bard", plugin.guild_invite.observation(cfg, me, session)[1])

            del roster[579]
            self.assertIsNone(plugin.guild_invite.start(cfg, target, me, command))
            self.assertTrue(plugin.handle_joymax(0xB0F3, struct.pack("<BH", 2, 0x4C16)))
            self.assertEqual(thread.call_args.kwargs["args"], (cfg, target, command["id"], False))
            self.assertIsNone(plugin.guild_invite.start(cfg, target, me, command))
            thread.reset_mock()
            plugin.handle_silkroad(0x70F3, struct.pack("<I", 999))
            plugin.handle_joymax(0xB0F3, struct.pack("<BH", 2, 0x4C16))
            thread.assert_not_called()
            self.assertIsNone(plugin.guild_invite.observation(cfg, me, session))

            plugin.guild_invite.reset()
            plugin.get_party.return_value = None
            get_players.return_value = None
            me.update(region=(92 << 8) | 135, x=10, y=10)
            spawned = {821: {"name": "Native Visitor", "region": me["region"], "x": 20, "y": 10,
                             "_spawn_guildless": True, "_spawn_life_state": 1, "_spawn_job_suit": False}}
            with patch.object(plugin.nearby_spawns, "snapshot", return_value=spawned) as read_spawns:
                inject.reset_mock()
                spawn_choice = plugin.guild_invite.observation(cfg, me, session)[1]["Native Visitor"]
                spawn_request = {**command, "parameters":{"guild": guild, "player": "Native Visitor",
                                                          "expected_revision": spawn_choice[1]}}
                spawned[822] = spawned.pop(821)
                self.assertFalse(plugin.guild_invite.start(cfg, target, me, spawn_request))
                spawned[821] = spawned.pop(822)
                spawned[821]["_spawn_guildless"] = False
                self.assertFalse(plugin.guild_invite.start(cfg, target, me, spawn_request))
                spawned[821]["_spawn_guildless"] = True
                self.assertIsNone(plugin.guild_invite.start(cfg, target, me, spawn_request))
                inject.assert_called_once_with(0x70F3, struct.pack("<I", 821), False)

                plugin.guild_invite.reset()
                spawned.clear()
                self.assertEqual(plugin.guild_invite.observation(cfg, me, session)[1], {})
                read_spawns.return_value = None
                self.assertIsNone(plugin.guild_invite.observation(cfg, me, session))

    def test_guild_donation_sends_once_and_awaits_the_exact_native_acknowledgement(self):
        plugin = self.plugin
        target = {"server": "Legion", "name": "Blade"}
        cfg = {**self.config, "command_characters": [{**target, "actions": ["donate_guild_gp"]}]}
        me = {**plugin.get_character_data(), "guild": "Native Guild", "sp": 120, "dead": False, "locale": plugin.VSRO}
        plugin.get_character_data.return_value = me
        scope = plugin.event_scope(cfg, me["server"], me["name"], me["account_id"])
        session = (scope, plugin.game_epoch)
        plugin.active_game_frame = (scope, int(time.time()))
        roster = {576: {"name": "Blade", "donated_gp": 380}}
        native = plugin.guild_donation
        with patch.object(plugin.phBot, "get_guild", return_value=roster, create=True), \
             patch.object(plugin.phBot, "inject_joymax", return_value=None, create=True) as inject, \
             patch.object(plugin.threading, "Thread") as thread:
            snapshot = native.observation(cfg, me, session)
            self.assertEqual(snapshot["guild"], "Native Guild")
            self.assertEqual(snapshot["available_sp"], 120)
            command = {"action": "donate_guild_gp", "id": "fixture-receipt", "expires": int(time.time()) + 60,
                       "_local_session": session, "parameters": {"guild": "Native Guild",
                          "expected_revision": snapshot["revision"], "skill_points": 25}}
            self.assertFalse(native.start(cfg, target, {**me, "sp": 24}, command))
            self.assertFalse(native.start(cfg, target, {**me, "guild": "Another guild"}, command))
            self.assertFalse(native.start(cfg, target, me, {**command, "_local_session": (scope, plugin.game_epoch + 1)}))
            inject.assert_not_called()
            self.assertIsNone(native.start(cfg, target, me, command))
            self.assertFalse(native.start(cfg, target, me, command))
            inject.assert_called_once_with(0x7258, struct.pack("<I", 25), False)
            self.assertTrue(plugin.handle_joymax(0xB258, struct.pack("<BI", 1, 24)))
            thread.assert_not_called()
            self.assertTrue(plugin.handle_joymax(0xB258, struct.pack("<BI", 1, 25)))
            self.assertEqual(thread.call_args.kwargs["args"], (cfg, target, command["id"], True))
            self.assertEqual(thread.call_args.kwargs["kwargs"]["expected_credential"], scope[-1])
            plugin.handle_joymax(0xB258, struct.pack("<BI", 1, 25))
            thread.assert_called_once()
            self.assertIsNone(native.observation(cfg, me, session))

            roster[576]["donated_gp"] = 405
            refreshed = native.observation(cfg, me, session)
            command["parameters"]["expected_revision"] = refreshed["revision"]
            thread.reset_mock()
            self.assertIsNone(native.start(cfg, target, me, command))
            plugin.handle_silkroad(0x7258, struct.pack("<I", 25))
            plugin.handle_joymax(0xB258, struct.pack("<BI", 1, 25))
            plugin.handle_joymax(0xB258, struct.pack("<BI", 1, 25))
            thread.assert_not_called()
            self.assertIsNone(native.observation(cfg, me, session))

            roster[576]["donated_gp"] = 430
            command["parameters"]["expected_revision"] = native.observation(cfg, me, session)["revision"]
            self.assertIsNone(native.start(cfg, target, me, command))
            plugin.handle_joymax(0xB258, struct.pack("<BH", 2, 0x4C32))
            self.assertEqual(thread.call_args.kwargs["args"], (cfg, target, command["id"], False))
            self.assertIsNotNone(native.observation(cfg, me, session))

    def test_isro_vip_uses_the_expiry_word_from_the_current_fragmented_login(self):
        plugin = self.plugin
        config = dict(self.config, vip_login_unix_characters=self.config["characters"])
        plugin.CONFIG.write_text(json.dumps(config))
        me = dict(plugin.get_character_data(), model=1907, locale=plugin.ISRO)
        scope = plugin.event_scope(config, "Legion", "Blade", 17)
        expires = int(time.time()) + 7200

        def observe(expiry, tail=b""):
            data = bytes(4) + struct.pack("<I", me["model"]) + bytes(53) + struct.pack("<I", expiry) + tail
            plugin.handle_joymax(0x34A5, b"")
            plugin.handle_joymax(0x3013, data[:63])
            plugin.handle_joymax(0x3013, data[63:])
            return plugin.handle_joymax(0x34A6, b"")

        with patch.object(plugin.phBot, "get_locale", return_value=plugin.ISRO, create=True) as locale:
            plugin.joined_game()
            self.assertTrue(observe(expires, b"later character fields"))
            sample = plugin.native_vip.sample(config, me, scope, plugin.ISRO)
            self.assertEqual(sample["period_ends_at"], expires)
            self.assertEqual(sample["game_session"], plugin.game_session_id(plugin.game_epoch))
            self.assertEqual(sample["source"], "isro_login_unix")
            self.assertIsNone(plugin.native_vip.sample(config, {**me, "model":1908}, scope, plugin.ISRO))
            self.assertIsNone(plugin.native_vip.sample(config, me, (*scope[:-1], b"other"), plugin.ISRO))
            self.assertIsNone(plugin.native_vip.sample({**self.config, "vip_login_unix_characters": []}, me, scope, plugin.ISRO))
            plugin.joined_game()
            self.assertIsNone(plugin.native_vip.sample(config, me, scope, plugin.ISRO))
            observe(0)
            self.assertIsNone(plugin.native_vip.sample(config, me, scope, plugin.ISRO)["period_ends_at"])
            observe(123456)  # A relative number cannot be read as a current Unix expiry.
            self.assertIsNone(plugin.native_vip.sample(config, me, scope, plugin.ISRO))
            locale.return_value = plugin.VSRO
            observe(expires)
            self.assertIsNone(plugin.native_vip.sample(config, me, scope, plugin.ISRO))

    def test_game_ping_uses_only_the_current_native_agent_and_unique_process_socket(self):
        plugin = self.plugin
        config = dict(self.config, game_ping_characters=self.config["characters"])
        plugin.CONFIG.write_text(json.dumps(config))
        host, port = b"192.0.2.47", 15884
        packet = struct.pack("<BIH", 1, 115, len(host)) + host + struct.pack("<H", port)
        destination = plugin.vsro_agent_address(packet)
        self.assertEqual(destination, (int.from_bytes(bytes((192, 0, 2, 47)), "little"), port))
        for invalid in (b"\x02\x05", packet + b"\x00", packet[:-1], packet[:-2] + b"\x00\x00"):
            self.assertIsNone(plugin.vsro_agent_address(invalid))
        local, alternate, pid = 9, 10, 41
        remote_port = socket.htons(port)
        rows = [(4, local, 1, destination[0], remote_port, pid),         # Connecting
                (5, alternate, 2, destination[0], remote_port, pid + 1), # Different process
                (5, local, 3, destination[0], remote_port - 1, pid),    # Different endpoint
                (5, alternate, 4, destination[0] + 1, remote_port, pid)]
        self.assertIsNone(plugin.game_tcp_source(iter(rows), pid, destination))
        matching = (5, local, 5, destination[0], remote_port, pid)
        self.assertEqual(plugin.game_tcp_source(iter(rows + [matching]), pid, destination), local)
        self.assertIsNone(plugin.game_tcp_source(iter(rows + [matching, matching]), pid, destination))

        scope = plugin.event_scope(config, "Legion", "Blade", 17)
        report = {"server": "Legion", "name": "Blade", "at": int(time.time())}
        probes = []

        class DeferredProbe:
            def __init__(self, target, args, daemon):
                self.run = lambda: target(*args)
                self.started = False
                self.finished = False

            def start(self):
                self.started = True
                probes.append(self)

            def is_alive(self):
                return self.started and not self.finished

            def finish(self):
                self.run()
                self.finished = True

        with patch.object(plugin.phBot, "get_locale", return_value=plugin.VSRO, create=True), \
             patch.object(plugin, "windows_game_ping", return_value=0) as ping, \
             patch.object(plugin.threading, "Thread", DeferredProbe):
            clock = time.monotonic()
            interval = plugin.GAME_PING_SAMPLE_SECONDS
            plugin.connected()
            self.assertTrue(plugin.handle_joymax(0xA102, packet))
            # Changing from the gateway to the agent can include both callbacks.
            plugin.disconnected()
            plugin.connected()
            plugin.game_ping.tick(config, plugin.active_game_frame, clock)
            self.assertEqual(probes, [])
            plugin.joined_game()
            plugin.active_game_frame = (scope, report["at"])
            disabled = {**config, "game_ping_characters": []}
            plugin.game_ping.tick(disabled, plugin.active_game_frame, clock)
            self.assertEqual(probes, [])
            plugin.game_ping.tick(config, plugin.active_game_frame, clock)
            self.assertEqual(len(probes), 1)
            self.assertIsNone(plugin.game_ping.take(config, report, scope))
            ping.assert_not_called()

            later = {**report, "at": report["at"] + 1}
            plugin.active_game_frame = (scope, later["at"])
            plugin.game_ping.tick(config, plugin.active_game_frame, clock + interval)
            self.assertEqual(len(probes), 1)
            probes[-1].finish()
            self.assertIsNone(plugin.game_ping.take(config, report, scope))
            self.assertIsNone(plugin.game_ping.take(disabled, later, scope))
            replacement_scope = (*scope[:-1], b"replacement fixture digest")
            plugin.active_game_frame = (replacement_scope, later["at"])
            self.assertIsNone(plugin.game_ping.take(config, later, replacement_scope))
            plugin.active_game_frame = (scope, later["at"])
            self.assertEqual(plugin.game_ping.take(config, later, scope),
                             {"ms": 0, "source": "game_host_icmp"})
            self.assertIsNone(plugin.game_ping.take(config, later, scope))
            ping.assert_called_once_with(destination)

            plugin.game_ping.tick(config, plugin.active_game_frame, clock + interval / 2)
            self.assertEqual(len(probes), 1)
            plugin.game_ping.tick(config, plugin.active_game_frame, clock + interval)
            probes[-1].finish()
            _, observed, _ = plugin.game_ping.result
            with patch.object(plugin.time, "monotonic", return_value=observed + plugin.GAME_PING_MAX_AGE_SECONDS + 1):
                self.assertIsNone(plugin.game_ping.take(config, later, scope))

            ping.side_effect = lambda _: plugin.disconnected() or 78
            plugin.game_ping.tick(config, plugin.active_game_frame, clock + 2 * interval)
            probes[-1].finish()
            self.assertIsNone(plugin.game_ping.take(config, later, scope))
            plugin.joined_game()
            plugin.active_game_frame = (scope, report["at"])
            self.assertIsNone(plugin.game_ping.take(config, report, scope))
            self.assertEqual(ping.call_count, 3)

    def test_avatar_login_and_inventory_moves_remain_scoped_to_the_observed_character(self):
        plugin = self.plugin
        config = dict(self.config, avatar_characters=self.config["characters"])
        plugin.CONFIG.write_text(json.dumps(config))
        me = dict(plugin.get_character_data(), model=1907, locale=plugin.VSRO)
        scope = plugin.event_scope(config, "Legion", "Blade", 17)
        names = {
            90: {"name": "Native potion", "tid1": 3, "tid2": 1},
            91: {"name": "Native pet", "tid1": 2, "tid2": 1, "tid3": 2},
            92: {"name": "Native dress", "tid1": 1, "tid2": 13, "tid3": 2, "servername": "ITEM_NATIVE_DRESS"},
            93: {"name": "Native attachment", "tid1": 1, "tid2": 13, "tid3": 3, "servername": "ITEM_NATIVE_ATTACH"},
            94: {"name": "Native spirit", "tid1": 1, "tid2": 14, "tid3": 1, "servername": "ITEM_NATIVE_SPIRIT"},
        }
        catalog = plugin.ItemCatalog({(model, names[model]["servername"]): False for model in (92, 93, 94)}, {
            321: ("Strength", "Strength %1 Increase (+%2%)"),
        }, {})

        def wear_record(model, plus, word, strength, rent=0):
            attributes = b"" if strength is None else struct.pack("<II", 321, strength)
            rental = struct.pack("<I", rent) + (bytes(10) if rent else b"")
            return (rental + struct.pack("<IBQIB", model, plus, 31, word, int(bool(attributes)))
                    + attributes + b"\x01\x00\x02\x00")

        header = bytes(4) + struct.pack("<I", me["model"]) + bytes(52)
        potion = struct.pack("<BIIH", 14, 0, 90, 3)
        pet = struct.pack("<BIIBIH", 15, 0, 91, 2, 1200, 3) + b"Pet" + struct.pack("<IB", 60, 0)
        remaining = 7201
        observed_at = 1_800_000_000
        expires = observed_at + remaining
        spirit = b"\x0d" + wear_record(94, 2, 0x80000000 | remaining, 3)
        dress = b"\x02" + wear_record(92, 4, 0, 5, rent=1)
        attachment = b"\x03" + wear_record(93, 0, 0, None)
        login = header + b"\x20\x03" + spirit + potion + pet + b"\x05\x02" + dress + attachment + b"\x00\x01"
        empty = header + b"\x20\x00\x05\x00\x00"
        native = plugin.character_inventory

        def receive_login(body):
            plugin.handle_joymax(0x34A5, b"")
            plugin.handle_joymax(0x3013, body[:49])
            plugin.handle_joymax(0x3013, body[49:])
            plugin.handle_joymax(0x34A6, b"")

        def snapshot(publisher=config):
            return native.snapshot(publisher, me, scope, plugin.VSRO)

        def bag_rows(*slots):
            rows = [plugin.slot_item(slot, bag[slot]) for slot in slots]
            native.project_rolls(config, me, scope, plugin.VSRO, native.rolls, rows)
            return rows

        def blue(family, strength=None):
            source = {"family": family, "blue_options": int(strength is not None)}
            if strength is not None:
                source["blue_attributes"] = [{"id": 321, "label": f"Strength {strength} Increase"}]
            return source

        bag = [None] * 18
        bag[13] = {"model": 94, "name": "Unverified bag label", "plus": 2, "quantity": 1, "durability": 0x80000064}
        plugin.get_inventory.return_value = {"items": bag}

        with patch.object(plugin.phBot, "get_locale", return_value=plugin.VSRO, create=True), \
             patch.object(plugin.phBot, "get_item", side_effect=names.get, create=True), \
             patch.object(plugin, "read_item_catalog", return_value=catalog):
            self.assertIsNone(snapshot())
            plugin.joined_game()
            with patch.object(plugin.time, "time", return_value=observed_at):
                receive_login(login)
            for word in (remaining, 0xFFFFFFFF):
                _, row = plugin.read_vsro_item_record(wear_record(94, 2, word, 3), 0, character_data=True)
                self.assertNotIn("expires_at", row)
            basic = [
                {"slot": 2, "model": 92, "name": "Native dress", "quantity": 1, "plus": 4, "avatar_kind": "dress"},
                {"slot": 3, "model": 93, "name": "Native attachment", "quantity": 1, "plus": 0, "avatar_kind": "attachment"},
            ]
            self.assertEqual(snapshot(), {"size": 5, "items": [
                dict(basic[0], code="ITEM_NATIVE_DRESS", facts={"rare": False}, roll_source=blue(13, 5)),
                dict(basic[1], code="ITEM_NATIVE_ATTACH", facts={"rare": False}, roll_source=blue(13)),
            ]})
            self.assertEqual(snapshot(dict(config, equipment_roll_characters=[]))["items"], basic)
            with patch.object(plugin, "read_item_catalog", return_value=None):
                self.assertEqual(snapshot()["items"][0]["roll_source"], {"family": 13, "blue_options": 1})
            self.assertIsNone(plugin.character_inventory.snapshot(config, {**me, "model": 1908}, scope, plugin.VSRO))
            self.assertIsNone(plugin.character_inventory.snapshot(config, me, (*scope[:-1], b"different"), plugin.VSRO))
            plugin.handle_joymax(0xB034, b"\x02\x34\x12")
            self.assertEqual(len(snapshot()["items"]), 2)
            plugin.handle_joymax(0xB034, bytes((1, 0x23, 2, 16, 0, 0, 1, 0x23, 3, 17, 0, 0)))
            self.assertEqual(snapshot(), {"size": 5, "items": []})
            bag[16] = {"model": 92, "name": "Native dress", "plus": 4, "quantity": 1}
            bag[17] = {"model": 93, "name": "Native attachment", "plus": 0, "quantity": 1}
            spirit_row, dress_row, attachment_row = bag_rows(13, 16, 17)
            self.assertNotIn("durability", spirit_row)
            self.assertEqual(spirit_row["roll_source"], dict(blue(14, 3), expires_at=expires))
            self.assertEqual(dress_row["roll_source"], blue(13, 5))
            self.assertEqual(attachment_row["roll_source"], blue(13))
            plugin.handle_joymax(0x34AA, b"\x02\x34\x12")
            self.assertEqual(bag_rows(16)[0]["roll_source"], blue(13, 5))
            plugin.handle_joymax(0x34AA, b"\x01\x01\x10" + wear_record(92, 4, 0, 8))
            self.assertEqual(bag_rows(16)[0]["roll_source"], blue(13, 8))
            self.assertTrue(plugin.handle_silkroad(0x7034, bytes((0x24, 13, 4))))
            bag[13] = None  # phBot can process the move before the callback.
            plugin.handle_joymax(0xB034, bytes((1, 0x24, 13, 0, 0, 0, 0)))
            plugin.handle_joymax(0xB034, bytes((1, 0x24, 16, 4, 0, 0, 0)))
            self.assertEqual(snapshot()["items"], [
                {"slot": 0, "model": 94, "name": "Native spirit", "quantity": 1, "plus": 2,
                 "avatar_kind": "spirit", "code": "ITEM_NATIVE_SPIRIT", "facts": {"rare": False},
                 "roll_source": dict(blue(14, 3), expires_at=expires)},
                dict(basic[0], slot=4, code="ITEM_NATIVE_DRESS", facts={"rare": False}, roll_source=blue(13, 8)),
            ])
            with patch.object(plugin.time, "time", return_value=observed_at + 30):
                plugin.handle_joymax(0x3078, b"\x03\x04")  # The dress slot cannot expire as a Spirit.
                plugin.handle_joymax(0x3078, b"\x02\x00")
                self.assertEqual(snapshot()["items"][0]["roll_source"]["expires_at"], expires)
            basic_spirit = snapshot(dict(config, equipment_roll_characters=[]))["items"][0]
            self.assertEqual(basic_spirit["roll_source"], {"family": 14, "expires_at": expires})
            plugin.handle_joymax(0x3078, b"\x03\x00")
            self.assertEqual(snapshot()["items"][0]["roll_source"]["expires_at"], 0)
            self.assertTrue(plugin.handle_silkroad(0x7034, bytes((0x24, 17, 1))))
            plugin.handle_joymax(0x34AA, b"\x01\x01\x11" + wear_record(93, 0, 0, 9))
            bag[17] = None  # A changed observation makes the older outgoing hint unfit for detail.
            plugin.handle_joymax(0xB034, bytes((1, 0x24, 17, 1, 0, 0, 0)))
            self.assertEqual(snapshot()["items"][-1], dict(basic[1], slot=1))
            plugin.handle_joymax(0xB034, bytes((1, 0x23, 0, 13, 0, 0, 0)))
            bag[13] = {"model": 94, "name": "Native spirit", "plus": 2, "quantity": 1}
            self.assertEqual(bag_rows(13)[0]["roll_source"]["expires_at"], 0)
            plugin.handle_joymax(0xB034, bytes((1, 0x24, 14, 3, 0, 0, 0)))
            self.assertIsNone(snapshot())
            receive_login(login[:70])
            self.assertIsNone(snapshot())
            receive_login(empty)
            self.assertEqual(snapshot(), {"size": 5, "items": []})
            plugin.disconnected()
            self.assertIsNone(snapshot())
            receive_login(login)
            self.assertIsNone(snapshot())

    def test_native_inventory_rolls_follow_slots_with_the_same_model_and_plus(self):
        plugin = self.plugin
        config = {**self.config, "avatar_characters": []}
        plugin.CONFIG.write_text(json.dumps(config))
        me = dict(plugin.get_character_data(), model=1907, locale=plugin.VSRO)
        scope = plugin.event_scope(config, "Legion", "Blade", 17)
        models = {731: {"name": "Native weapon", "servername": "ITEM_NATIVE_WEAPON", "tid1": 1, "tid2": 6, "max_stack": 1},
                  732: {"name": "Native ring", "tid1": 1, "tid2": 5, "max_stack": 1},
                  733: {"name": "Native potion", "tid1": 3, "tid2": 3}}
        catalog = plugin.ItemCatalog({(731, "ITEM_NATIVE_WEAPON"): False}, {
            321: ("Strength", "Strength %1 Increase (+%2%)"),
        }, {})
        header = bytes(4) + struct.pack("<I", me["model"]) + bytes(52)
        def record(model, variance, *attributes):
            return (struct.pack("<IIBQIB", 0, model, 7, variance, 92, len(attributes))
                    + b"".join(struct.pack("<II", option, value) for option, value in attributes)
                    + b"\x01\x00\x02\x00")

        login = (header + b"\x10\x03\x06" + record(731, 31, (321, 4)) + b"\x0d" + record(731, 0)
                 + b"\x09" + record(732, 12) + b"\x05\x00\x00")
        slots = [None] * 16
        weapon = {"model": 731, "name": "Native weapon", "plus": 7, "quantity": 1}
        slots[6] = slots[13] = weapon
        slots[9] = {"model": 732, "name": "Native ring", "plus": 7, "quantity": 1}
        bag = {"size": len(slots), "items": slots}
        plugin.get_inventory.return_value = bag
        native = plugin.character_inventory

        def receive_login(body):
            plugin.handle_joymax(0x34A5, b"")
            plugin.handle_joymax(0x3013, body[:74])
            plugin.handle_joymax(0x3013, body[74:])
            plugin.handle_joymax(0x34A6, b"")

        def sources(*, for_scope=scope, observed="current"):
            if observed == "current":
                observed = native.rolls
            snapshot = plugin.live_inventory_snapshot(config, "Legion", bag)
            rows = snapshot["carried"]["items"] + snapshot["equipment"]["items"]
            native.project_rolls(config, me, for_scope, plugin.VSRO, observed, rows, complete=True)
            return {row["slot"]: row["roll_source"] for row in rows if "roll_source" in row}

        def variances(**options):
            return {slot: source["variance"] for slot, source in sources(**options).items()}

        with patch.object(plugin.phBot, "get_locale", return_value=plugin.VSRO, create=True), \
             patch.object(plugin.phBot, "get_item", side_effect=models.get, create=True), \
             patch.object(plugin, "read_item_catalog", return_value=catalog) as catalog_read:
            plugin.joined_game()
            receive_login(login)
            self.assertIsNone(native.snapshot(config, me, scope, plugin.VSRO))
            self.assertEqual(variances(), {6: 31, 9: 12, 13: 0})
            self.assertEqual(sources()[6]["blue_attributes"], [{"id": 321, "label": "Strength 4 Increase"}])
            self.assertEqual(sources()[13]["blue_options"], 0)
            before_swap = native.rolls
            # The public phBot inventory fields look identical before and after this swap.
            plugin.handle_joymax(0xB034, struct.pack("<BBBBHB", 1, 0, 6, 13, 1, 0))
            self.assertEqual(variances(observed=before_swap), {})
            self.assertEqual(variances(), {6: 0, 9: 12, 13: 31})
            self.assertEqual(sources()[13]["blue_attributes"], [{"id": 321, "label": "Strength 4 Increase"}])
            catalog_read.return_value = plugin.ItemCatalog({}, catalog.magic_options, {})
            self.assertEqual(sources()[13]["blue_options"], 1)
            self.assertNotIn("blue_attributes", sources()[13])
            catalog_read.return_value = catalog
            # A confirmed whole-item move into an empty destination can use zero quantity.
            plugin.handle_joymax(0xB034, struct.pack("<BBBBHB", 1, 0, 13, 14, 0, 0))
            slots[14], slots[13] = slots[13], None
            self.assertEqual(variances(), {6: 0, 9: 12, 14: 31})
            plugin.handle_joymax(0xB034, bytes((1, 6, 13)) + record(731, 4))
            slots[13] = weapon
            self.assertEqual(variances(), {6: 0, 9: 12, 13: 4, 14: 31})
            plugin.active_config = config
            plugin.active_game_frame = (scope, int(time.time()))
            plugin.get_character_data.return_value = me
            added = bytes((1, plugin.SERVER_ADD_ITEM, 13, 0x23))
            plugin.handle_joymax(0xB034, bytes((2, plugin.SERVER_ADD_ITEM)))
            self.assertEqual(variances(), {6: 0, 9: 12, 13: 4, 14: 31})
            plugin.handle_joymax(0xB034, added + record(731, 25, (321, 8)))
            self.assertEqual(variances(), {6: 0, 9: 12, 13: 25, 14: 31})
            self.assertEqual(sources()[13]["blue_attributes"], [{"id": 321, "label": "Strength 8 Increase"}])
            plugin.handle_joymax(0xB034, added + record(731, 26) + b"\x00")
            self.assertEqual(variances(), {6: 0, 9: 12, 14: 31})
            plugin.handle_joymax(0xB034, added + record(731, 25))
            plugin.handle_joymax(0xB034, added + struct.pack("<IIH", 0, 733, 2))
            slots[13] = {"model": 733, "name": "Native potion", "quantity": 2}
            self.assertEqual(variances(), {6: 0, 9: 12, 14: 31})
            plugin.handle_joymax(0xB034, added + record(731, 19))
            self.assertEqual(variances(), {6: 0, 9: 12, 14: 31})  # phBot still reports the potion.
            plugin.handle_joymax(0xB034, added + record(731, 4))
            slots[13] = weapon
            self.assertEqual(variances(), {6: 0, 9: 12, 13: 4, 14: 31})
            self.assertFalse(plugin.event_buffer)
            plugin.handle_joymax(plugin.STONE_RESULT, bytes((1, 2, 1, 14)) + record(731, 27, (321, 6), (999, 2)))
            self.assertEqual(variances(), {6: 0, 9: 12, 13: 4, 14: 27})
            self.assertEqual(sources()[14]["blue_options"], 2)
            self.assertEqual(sources()[14]["blue_attributes"], [{"id": 321, "label": "Strength 6 Increase"}])
            plugin.handle_joymax(0xB150, bytes((1, 2, 0, 14, 0)) + record(731, 27, (321, 2)))
            self.assertEqual(sources()[14]["blue_attributes"], [{"id": 321, "label": "Strength 2 Increase"}])
            plugin.handle_joymax(0xB150, b"\x02\x23\x54")
            self.assertEqual(sources()[14]["blue_options"], 1)
            plugin.handle_joymax(0xB150, bytes((1, 2, 0, 14, 1)))
            self.assertEqual(variances(), {6: 0, 9: 12, 13: 4})
            plugin.handle_joymax(plugin.STONE_RESULT, bytes((1, 2, 1, 14)) + record(731, 27))
            slots[14] = {**weapon, "plus": 8}
            self.assertEqual(variances(), {6: 0, 9: 12, 13: 4})
            slots[14] = weapon
            self.assertEqual(variances(), {6: 0, 9: 12, 13: 4})
            plugin.handle_joymax(plugin.EXCHANGE_COMPLETED, b"")
            self.assertEqual(variances(), {6: 0, 9: 12})
            self.assertEqual(variances(for_scope=(*scope[:2], 18, *scope[3:])), {})
            self.assertEqual(variances(), {})
            receive_login(login[:-1])
            self.assertEqual(variances(), {})
            plugin.disconnected()
            self.assertEqual(variances(), {})

    def test_pickup_pet_rolls_follow_owned_pet_inventory_and_exact_transfers(self):
        plugin = self.plugin
        config = {**self.config, "avatar_characters": [], "item_watch_characters": []}
        plugin.CONFIG.write_text(json.dumps(config))
        me = {**plugin.get_character_data(), "model": 1907, "player_id": 1908, "locale": plugin.VSRO}
        plugin.get_character_data.return_value = me
        scope = plugin.event_scope(config, "Legion", "Blade", 17)
        gear = {"model": 731, "name": "Native weapon", "quantity": 1, "plus": 7}
        bag = [None] * 16
        plugin.get_inventory.return_value = {"items": bag, "size": len(bag)}
        pet_slots = [{}, gear, gear]
        pets = {}
        native = plugin.character_inventory

        def item(variance):
            return struct.pack("<IIBQI", 0, gear["model"], gear["plus"], variance, 92) + b"\0\x01\0\x02\0"

        def pet_data(uid=57, owner=me["player_id"]):
            prefix = struct.pack("<IIIIIH", uid, 7493, 0, 0, 0, 3) + b"Pet"
            return prefix + b"\x03\x02\x01" + item(5) + b"\x02" + item(9) + struct.pack("<IB", owner, 15)

        def move(operation, source, destination, *, uid=57, valid=True, tail=b""):
            packet = struct.pack("<BBIBB", int(valid), operation, uid, source, destination) + tail
            self.assertTrue(plugin.handle_joymax(0xB034, packet))

        def roll_views():
            state = native.roll_state
            rows = plugin.carried_items(bag, len(bag))
            containers, _ = plugin.collect_containers(me, bag, None, pets, None, None)
            pet = containers["pickup_pet"]
            native.project_rolls(config, me, scope, plugin.VSRO, state.player if state else None, rows, complete=True)
            native.project_pickup_pet_rolls(config, scope, state.pet if state else None, pets, pet)

            def variances(items):
                return {row["slot"]: row["roll_source"]["variance"] for row in items if "roll_source" in row}

            return variances(rows), variances(pet["items"] if pet else ())

        catalog = {731: {**gear, "tid1": 1, "tid2": 6, "max_stack": 1}}
        with patch.object(plugin.phBot, "get_locale", return_value=plugin.VSRO, create=True), \
             patch.object(plugin.phBot, "get_pets", return_value=pets, create=True), \
             patch.object(plugin.phBot, "get_item", side_effect=catalog.get, create=True):
            plugin.joined_game()
            login = bytes(4) + struct.pack("<I", me["model"]) + bytes(52) + b"\x10\x00\x05\x00\x00"
            plugin.handle_joymax(plugin.CHARACTER_DATA_BEGIN, b"")
            plugin.handle_joymax(plugin.CHARACTER_DATA_PART, login)
            plugin.handle_joymax(plugin.CHARACTER_DATA_END, b"")
            # Native summons may arrive before phBot inserts the current pet in get_pets().
            plugin.handle_joymax(plugin.PET_DATA, pet_data())
            pets[57] = {"type": "pick", "model": 7493, "items": pet_slots}
            pets[58] = {"type": "transport", "model": 7493, "items": [gear]}
            self.assertEqual(roll_views(), ({}, {1: 5, 2: 9}))

            move(plugin.PET_TO_PLAYER, 2, 13, valid=False)
            self.assertEqual(roll_views(), ({}, {1: 5, 2: 9}))
            move(plugin.PET_TO_PLAYER, 2, 13)
            bag[13], pet_slots[2] = gear, None
            self.assertEqual(roll_views(), ({13: 9}, {1: 5}))
            move(plugin.PLAYER_TO_PET, 13, 0)
            pet_slots[0], bag[13] = gear, None
            self.assertEqual(roll_views(), ({}, {0: 9, 1: 5}))
            move(plugin.PET_SLOT_MOVE, 0, 1, tail=struct.pack("<H", 1))
            self.assertEqual(roll_views(), ({}, {0: 5, 1: 9}))
            plugin.handle_joymax(0xB034, struct.pack("<BBIB", 1, plugin.PICKUP_TO_PET, 57, 2) + item(31))
            pet_slots[2] = gear
            self.assertEqual(roll_views(), ({}, {0: 5, 1: 9, 2: 31}))
            move(plugin.PET_TO_PLAYER, 2, 13, uid=58)
            bag[13] = gear
            self.assertEqual(roll_views(), ({}, {0: 5, 1: 9, 2: 31}))
            move(plugin.PET_TO_PLAYER, 2, 13, tail=b"\xff")
            self.assertEqual(roll_views(), ({}, {}))

            plugin.handle_joymax(plugin.PET_UPDATE, struct.pack("<IBBBB", 57, 2, 3, 1, 2) + item(8))
            self.assertEqual(roll_views(), ({}, {2: 8}))
            plugin.handle_joymax(plugin.PET_UPDATE, struct.pack("<IB", 57, 1))
            self.assertEqual(roll_views(), ({}, {}))
            plugin.handle_joymax(plugin.PET_DATA, pet_data(owner=1))
            self.assertEqual(roll_views(), ({}, {}))
            plugin.handle_joymax(plugin.PET_DATA, pet_data())
            self.assertEqual(roll_views(), ({}, {1: 5, 2: 9}))
            pets[57]["model"] = 7494
            self.assertEqual(roll_views(), ({}, {}))
            pets[57]["model"] = 7493
            self.assertEqual(roll_views(), ({}, {}))
            plugin.handle_joymax(plugin.PET_DATA, pet_data())
            plugin.handle_joymax(plugin.ENTITY_DESPAWN, struct.pack("<I", 57))
            self.assertEqual(roll_views(), ({}, {}))
            plugin.handle_joymax(plugin.PET_DATA, pet_data())
            plugin.disconnected()
            self.assertEqual(roll_views(), ({}, {}))

    def test_chest_rolls_require_complete_scoped_frames_and_current_open_chest_for_transfers(self):
        plugin = self.plugin
        me = {**plugin.get_character_data(), "model": 1907, "guild": "Native guild", "locale": plugin.VSRO}
        plugin.get_character_data.return_value = me
        scope = plugin.event_scope(self.config, "Legion", "Blade", 17)
        gear = {"model": 731, "name": "Native weapon", "quantity": 1, "plus": 7}
        bag = [None] * 16
        bag[13] = gear
        plugin.get_inventory.return_value = {"items": bag, "size": len(bag)}
        plugin.phBot.get_storage.return_value = None
        guild = {"size": 4, "items": [], "gold": 17}
        native = plugin.character_inventory
        catalog = {731: {**gear, "tid1": 1, "tid2": 6, "max_stack": 1}}

        def item(variance):
            return struct.pack("<IIBQI", 0, gear["model"], gear["plus"], variance, 92) + b"\0\x01\0\x02\0"

        def inventory(size, *rows):
            return bytes((size, len(rows))) + b"".join(bytes((slot,)) + item(value) for slot, value in rows)

        def receive_chest(begin, part, end, body):
            plugin.handle_joymax(begin, bytes(8))
            plugin.handle_joymax(part, body[:7])
            plugin.handle_joymax(part, body[7:])
            plugin.handle_joymax(end, b"")

        def views():
            state = native.roll_state
            rows = plugin.carried_items(bag, len(bag))
            storage = native.snapshot_personal_storage(me, plugin.phBot.get_storage())
            containers, _ = plugin.collect_containers(me, bag, storage, {}, None, None)
            native.project_rolls(self.config, me, scope, plugin.VSRO, state.player, rows, complete=True)
            native.project_chest_rolls(self.config, me, scope, state.chests, containers)
            return rows, containers

        def variances(rows):
            return {row["slot"]: row["roll_source"]["variance"] for row in rows if "roll_source" in row}

        with patch.object(plugin.phBot, "get_locale", return_value=plugin.VSRO, create=True), \
             patch.object(plugin.phBot, "get_guild_storage", return_value=guild, create=True), \
             patch.object(plugin.phBot, "get_item", side_effect=catalog.get, create=True):
            plugin.joined_game()
            login = bytes(4) + struct.pack("<I", me["model"]) + bytes(52) + inventory(16, (13, 11)) + b"\x05\0\0"
            plugin.handle_joymax(plugin.CHARACTER_DATA_BEGIN, b"")
            plugin.handle_joymax(plugin.CHARACTER_DATA_PART, login)
            plugin.handle_joymax(plugin.CHARACTER_DATA_END, b"")
            rows, frames = views()
            self.assertEqual(variances(rows), {13: 11})
            self.assertIsNone(frames["storage"])
            self.assertIsNone(frames["guild"])

            storage_slots = [{}, gear, gear, None]
            plugin.phBot.get_storage.return_value = {"size": 4, "items": [None] * 4}
            receive_chest(0x3047, 0x3049, 0x3048, inventory(4, (1, 5), (2, 9)))
            self.assertIsNone(views()[1]["storage"])
            plugin.phBot.get_storage.return_value = {"size": 4, "items": storage_slots}
            self.assertEqual(variances(views()[1]["storage"]["items"]), {1: 5, 2: 9})
            plugin.handle_joymax(0xB034, struct.pack("<BBBBH", 1, 0x01, 1, 2, 1))
            self.assertEqual(variances(views()[1]["storage"]["items"]), {1: 9, 2: 5})
            plugin.handle_joymax(0xB034, bytes((1, 0x03, 1, 14)))
            bag[14], storage_slots[1] = gear, None
            plugin.handle_joymax(0xB034, bytes((1, 0x02, 13, 3)))
            storage_slots[3], bag[13] = gear, None
            rows, frames = views()
            self.assertEqual(variances(rows), {14: 9})
            self.assertEqual(variances(frames["storage"]["items"]), {2: 5, 3: 11})
            plugin.handle_joymax(0xB034, bytes((1, 0x02, 14, 0, 255)))
            rows, frames = views()
            self.assertEqual(variances(rows), {})
            self.assertEqual(variances(frames["storage"]["items"]), {})

            plugin.handle_joymax(0x3047, bytes(8))
            plugin.handle_joymax(0x3049, inventory(4, (2, 23)))
            receive_chest(0x3253, 0x3255, 0x3254, inventory(4))
            plugin.handle_joymax(0x3048, b"")
            _, frames = views()
            self.assertEqual(variances(frames["storage"]["items"]), {})
            self.assertEqual(frames["guild"], {"size": 4, "items": [], "gold": 17, "observed": True})

            plugin.handle_joymax(0xB034, b"\x01\x06\x0d" + item(19))
            bag[13] = gear
            plugin.handle_joymax(0xB034, bytes((1, 0x1E, 13, 2)))
            bag[13], guild["items"] = None, [None, None, gear, None]
            self.assertEqual(variances(views()[1]["guild"]["items"]), {2: 19})
            plugin.handle_joymax(plugin.NPC_CLOSE_RESULT, b"\x01")
            self.assertEqual(variances(views()[1]["guild"]["items"]), {2: 19})
            plugin.handle_joymax(0xB034, bytes((1, 0x1F, 2, 13)))
            bag[13], guild["items"][2] = gear, None
            self.assertEqual(variances(views()[0]), {})

            guild["items"][2] = gear
            plugin.handle_joymax(0x3253, bytes(8))
            plugin.handle_joymax(0x3255, inventory(4, (2, 27)))
            me["guild"] = "New native guild"
            plugin.handle_joymax(0x3254, b"")
            self.assertEqual(variances(views()[1]["guild"]["items"]), {})
            receive_chest(0x3253, 0x3255, 0x3254, inventory(4, (2, 31)))
            plugin.handle_joymax(0xB034, bytes((1, 0x1F, 2, 13)))
            guild["items"][2] = None
            self.assertEqual(variances(views()[0]), {13: 31})

    def test_party_loot_selects_one_witness_and_resolves_native_recipient_and_item(self):
        plugin = self.plugin
        blade = {"server": "Legion", "name": "Blade"}
        bard = {"server": "Legion", "name": "Bard"}
        cleric = {"server": "Legion", "name": "Cleric"}
        config = {**self.config, "characters": [blade, bard, cleric],
                  "party_loot_characters": [blade, bard, cleric]}
        plugin.CONFIG.write_text(json.dumps(config))
        plugin.active_config = config
        plugin.get_party.return_value = {
            971: {"name": "Blade", "player_id": 51},
            972: {"name": "Bard", "player_id": 52},
            973: {"name": "Cleric", "player_id": 53},
        }

        def impersonate(member, locale=plugin.VSRO):
            me = {**member, "account_id": 17, "locale": locale}
            plugin.get_character_data.return_value = me
            scope = plugin.event_scope(config, me["server"], me["name"], me["account_id"])
            plugin.active_game_frame = (scope, 100)

        stack = struct.pack("<IIH", 973, 731, 4)
        equipment = struct.pack("<IIB", 971, 732, 7)
        items = {731: {"name": "Native stack", "tid1": 3},
                 732: {"name": "Native weapon", "tid1": 1, "tid2": 6}}
        with patch.object(plugin.phBot, "get_item", side_effect=items.get, create=True):
            impersonate(bard)
            self.assertTrue(plugin.handle_joymax(0x3068, stack))
            self.assertEqual(len(plugin.event_buffer), 0)
            impersonate(blade)
            plugin.handle_joymax(0x3068, stack)
            plugin.handle_joymax(0x3068, stack)
            plugin.handle_joymax(0x3068, stack[:-1])
            plugin.handle_joymax(0x3068, struct.pack("<IIH", 973, 731, 0))
            plugin.handle_joymax(0x3068, struct.pack("<IIH", 53, 731, 4))
            impersonate(cleric)
            plugin.handle_joymax(0x3068, equipment)
            impersonate(bard)
            plugin.handle_joymax(0x3068, equipment)
            plugin.handle_joymax(0x3068, struct.pack("<II", 971, 733))
            impersonate(bard, locale=18)
            plugin.handle_joymax(0x3068, equipment)
        entries = list(plugin.event_buffer)
        self.assertEqual([scope[1] for scope, _, _ in entries], ["Blade", "Blade", "Bard", "Bard"])
        receipts = [event for _, event, _ in entries]
        self.assertEqual(len({event["id"] for event in receipts}), 4)
        self.assertTrue(all(event["kind"] == "party_loot" for event in receipts))
        self.assertEqual(receipts[0]["label"], "Native stack")
        self.assertEqual(receipts[0]["party_loot"], {"recipient": "Cleric", "quantity": 4})
        self.assertEqual(receipts[2]["party_loot"], {"recipient": "Blade", "plus": 7, "tid1": 1, "tid2": 6})
        self.assertEqual(receipts[3]["party_loot"], {"recipient": "Blade"})
        self.assertIsNone(receipts[3]["label"])

    def test_premium_period_and_gold_time_have_separate_native_fields(self):
        plugin = self.plugin
        config = dict(self.config, premium_characters=self.config["characters"])
        plugin.CONFIG.write_text(json.dumps(config))
        me = dict(plugin.get_character_data(), locale=plugin.VSRO)
        plugin.get_character_data.return_value = me
        scope = plugin.event_scope(config, "Legion", "Blade", 17)
        session = (scope, plugin.game_epoch)
        model = 731
        period = 2 * 86400
        state = b"\x03\x01" + struct.pack("<III", model, period, 750 << 16 | 500) + b"\x01"
        expired = b"\x03\x01" + struct.pack("<III", model, 0, 0)
        native = {"name": "Native premium", "tid1": 3, "tid2": 13, "tid3": 4}
        with patch.object(plugin.phBot, "get_item", return_value=native, create=True) as get_item:
            self.assertTrue(plugin.handle_joymax(0x3206, state))  # State can arrive before the first report.
            observation = plugin.premium.sample(session, config, me, plugin.VSRO)
            self.assertEqual(observation["period_seconds"], period)
            self.assertEqual(observation["quota_seconds"], 1250)
            self.assertEqual(observation["name"], "Native premium")
            self.assertTrue(observation["paused"])
            self.assertEqual(observation["game_session"], plugin.game_session_id(plugin.game_epoch))
            self.assertTrue(plugin.handle_joymax(0x3206, b"\x03\x02" + bytes(6)))
            self.assertTrue(plugin.handle_joymax(0x3206, state[:-1]))
            self.assertTrue(plugin.handle_joymax(0x3206, b"\x03\x01" + struct.pack("<III", model + 1, 0, 0)))
            self.assertEqual(plugin.premium.observation, observation)

            get_item.return_value = {**native, "tid3": 2}
            plugin.handle_joymax(0x3206, expired)
            self.assertEqual(plugin.premium.observation, observation)
            get_item.return_value = None  # The native model and clock survive a missing display name.
            plugin.handle_joymax(0x3206, expired)
            self.assertEqual(plugin.premium.observation["period_seconds"], 0)
            self.assertEqual(plugin.premium.observation["quota_seconds"], 0)
            self.assertIsNone(plugin.premium.observation["name"])
            plugin.joined_game()
            self.assertIsNone(plugin.premium.sample((scope, plugin.game_epoch), config, me, plugin.VSRO))
            self.assertIsNone(plugin.premium.sample((scope, plugin.game_epoch), config, me, 18))

    def test_gold_log_follows_only_new_complete_native_lines_for_one_game_session(self):
        logs=self.root/"Log"
        logs.mkdir()
        path=logs/"Legion_Blade_Log.txt"
        native=b"[09:25:07] Storage: Storing [75] gold"
        pickup=b"[09:25:07] Picked 125 gold"
        path.write_bytes(native+b"\r\n"+pickup+b"\n"+native[:5])
        reader=self.plugin.GoldLog()
        def read(at,epoch=1,directory=logs,name="Blade",scope="first"):
            return reader.read(str(directory),scope,epoch,{"at":at,"server":"Legion","name":name})
        def append(data):
            with path.open("ab") as f: f.write(data)
        with patch.object(self.plugin,"CONFIG",self.root/"Config"/"Sroster.json"):
            self.assertIsNone(read(100))
            append(native[5:]+b"\n[09:25:07] Chat: "+native+b"\n"+native[:10])
            self.assertIsNone(read(120))
            append(native[10:]+b"\r\n"+native+b"\n"+pickup+b"\r\n"+pickup[:15])
            self.assertEqual(read(140), {
                "storage_deposit": {"from_at": 120, "amount": 150},
                "gold_pickup": {"from_at": 120, "amount": 125},
            })
            append(pickup[15:]+b"\n"+pickup+b" from chat\n[29:00:00] Picked 700 gold\n")
            self.assertEqual(read(160), {"gold_pickup": {"from_at": 140, "amount": 125}})
            append(native+b"\n")
            self.assertIsNone(read(180,epoch=2))
            append(native+b"\n")
            self.assertIsNone(read(200,epoch=2,scope="rotated"))
            path.write_bytes(b"new log\n"+native+b"\n")
            self.assertIsNone(read(220,epoch=2,scope="rotated"))
            self.assertIsNone(read(240,directory=self.root))
            self.assertIsNone(read(260,name="../Blade"))
            self.assertIsNone(read(280))
            append(b"x"*(reader.limit+1)+b"\n"+native+b"\n")
            self.assertIsNone(read(300))
            append(native+b"\n")
            self.assertIsNone(read(420))
            self.assertIsNone(read(440))

    def test_snapshot_cadence_recovers_enrollment_failed_upload_and_forced_readback(self):
        plugin = self.plugin
        wall = int(time.time())
        with patch.object(plugin.threading, "Thread") as worker, patch.object(
            plugin.time, "monotonic", return_value=100
        ) as clock, patch.object(plugin.time, "time", side_effect=lambda: wall + clock.return_value - 100):
            worker.return_value.is_alive.return_value = False
            plugin.CONFIG.write_text(json.dumps({**self.config, "characters": []}))
            plugin.event_loop()
            plugin.CONFIG.write_text(json.dumps({**self.config, "gameplay_writes": False}))
            clock.return_value = 101
            plugin.event_loop()
            worker.assert_not_called()
            clock.return_value = 105
            plugin.event_loop()
            worker.return_value.start.assert_called_once()
            self.assertTrue(worker.call_args.kwargs["args"][1]["continuous_snapshot"])
            # Failure to acknowledge an attempted anchor must not pause live data for 30s.
            clock.return_value = 106
            plugin.event_loop()
            clock.return_value = 111
            plugin.event_loop()
            self.assertEqual(worker.return_value.start.call_count, 2)
            plugin.last_confirmed_game_frame = plugin.active_game_frame
            # Isolate full report workers from independent command, event and measurement workers.
            with patch.object(plugin.live_measurements, "tick"), patch.object(plugin.world3d_publisher, "tick"), \
                 patch.object(plugin.radar_publisher, "tick"):
                clock.return_value = 140.9
                plugin.event_loop()
                self.assertEqual(worker.return_value.start.call_count, 2)
                worker.return_value.is_alive.return_value = True
                clock.return_value = 141
                plugin.event_loop()
                self.assertEqual(worker.return_value.start.call_count, 2)
                worker.return_value.is_alive.return_value = False
                clock.return_value = 142
                plugin.event_loop()
                self.assertEqual(worker.return_value.start.call_count, 3)
                plugin.next_report = 0
                clock.return_value = 142.5
                plugin.event_loop()
                self.assertEqual(worker.return_value.start.call_count, 3)
                clock.return_value = 143
                plugin.event_loop()
                self.assertEqual(worker.return_value.start.call_count, 4)

    def test_idle_native_ticks_limit_readers_and_renew_the_measurement_lease(self):
        plugin = self.plugin
        scope = plugin.event_scope(self.config, "Legion", "Blade", 17)
        plugin.last_confirmed_game_frame = plugin.active_game_frame = (scope, 50)
        publisher = plugin.live_measurements
        with patch.object(plugin.threading, "Thread") as thread, patch.object(publisher, "publish_inventory"):
            thread.return_value.is_alive.return_value = False
            for tick in range(100, 460, 10):
                publisher.tick(self.config, tick / 100)
            self.assertEqual(plugin.phBot.get_character_data.call_count, 4)
            self.assertEqual(plugin.phBot.get_inventory.call_count, 2)
            self.assertEqual(thread.call_count, 2)
            self.assertEqual([call.kwargs["args"][1]["sequence"] for call in thread.call_args_list], [1, 2])

    def test_console_reports_a_quiet_readable_source_separately_from_missing_or_disabled(self):
        plugin = self.plugin
        config_dir = self.root / "Config"
        config_dir.mkdir()
        (config_dir / "credential").write_text(self.token)
        logs = self.root / "Log"
        logs.mkdir()
        expected_log = logs / "Legion_Blade_Log.txt"
        different_log = logs / "Legion_Bard_Log.txt"
        different_log.touch()
        payload = {"server": "Legion", "name": "Blade", "at": 100}
        source = (str(logs), plugin.game_epoch)
        with patch.object(plugin, "CONFIG", config_dir / "Sroster.json"), \
             patch.object(plugin, "outcome", "fixture"), patch.object(plugin, "send") as send:
            plugin.publish(self.config, dict(payload), {}, log_source=source)
            self.assertIs(send.call_args.args[1]["native_log_available"], False)

            expected_log.touch()
            plugin.publish(self.config, dict(payload, at=101), {}, log_source=source)
            self.assertIs(send.call_args.args[1]["native_log_available"], True)
            self.assertNotIn("native_log", send.call_args.args[1])

            disabled = dict(self.config, native_log_characters=[])
            plugin.publish(disabled, dict(payload, at=102), {}, log_source=source)
            self.assertIs(send.call_args.args[1]["native_log_available"], False)

            expected_log.unlink()
            plugin.publish(self.config, dict(payload, at=103), {}, log_source=source)
            self.assertIs(send.call_args.args[1]["native_log_available"], False)
            self.assertNotIn(str(logs), json.dumps(send.call_args.args[1]))

    def test_console_log_capture_only_sends_typed_new_lines_after_opt_in(self):
        logs = self.root / "Log"
        logs.mkdir()
        path = logs / "Legion_Blade_Log.txt"
        path.write_bytes(b"")
        reader = self.plugin.GoldLog()

        def read(at, enabled):
            report = {"at": at, "server": "Legion", "name": "Blade", "masteries": {"Cold": 112},
                      "activity": {"mastery": {"skills": [{"name": "Frost blade"}]}}}
            return reader.read(str(logs), "fixture", 1, report, console=enabled)

        def append(data):
            with path.open("ab") as stream:
                stream.write(data)

        with patch.object(self.plugin, "CONFIG", self.root / "Config" / "Sroster.json"):
            self.assertIsNone(read(100, False))
            append(b"[09:25:07] Picked 125 gold\n[09:25:08] Script: Walking to -123, 45\n")
            self.assertEqual(read(120, True), {"gold_pickup": {"from_at": 100, "amount": 125}})
            append(b"[09:25:09] Chat: synthetic private message\n"
                   b"[09:25:10] Script: Walking to -123, 45 (extra text)\n"
                   b"[09:25:11] Script: Walking to -1000001, 45\n"
                   b"[09:25:12] Storage: Storing [25] gold\r\n"
                   b"[09:25:13] Picked 50 gold\n"
                   b"[09:25:14] Script: Walking to -123, 45\r\n"
                   b"[09:25:14] Gained 12,345,678 experience and 0 SP experience\n"
                   b"[09:25:14] Gained 12,34 experience and 10 SP experience\n"
                   b"[09:25:14] Gained 9,007,199,254,740,992 experience and 10 SP experience\n"
                   b"[09:25:14] You leveled up!\n"
                   b"[09:25:14] [Cold] mastery leveled up to [112]\n"
                   b"[09:25:14] [Cold] mastery leveled up to [256]\n"
                   b"[09:25:14] [Frost blade] has been leveled up\n"
                   b"[09:25:14] [Unknown text] has been leveled up\n"
                   b"[09:25:14] [\xff] has been leveled up\n"
                   b"[09:25:14] Returning to town due to plugin\n"
                   b"[09:25:14] Returning to town due to plugin with trailing text\n"
                   b"[09:25:14] Town: Loaded\n"
                   b"[09:25:15] Script: Walking to -")
            self.assertEqual(read(140, True), {
                "gold_pickup": {"from_at": 120, "amount": 50},
                "storage_deposit": {"from_at": 120, "amount": 25},
                "native_log": [
                    {"kind": "gold_deposit", "amount": 25},
                    {"kind": "gold_pickup", "amount": 50},
                    {"kind": "walk", "x": -123, "y": 45},
                    {"kind": "experience_gain", "amount": 12345678, "sp": 0},
                    {"kind": "character_level_up"},
                    {"kind": "mastery_level_up", "amount": 112, "label": "Cold"},
                    {"kind": "skill_level_up", "label": "Frost blade"},
                    {"kind": "skill_level_up", "label": None},
                    {"kind": "skill_level_up", "label": None},
                    {"kind": "return_to_town_plugin"},
                    {"kind": "town_loaded"},
                ],
            })
            append(b"2, 8\n")
            self.assertEqual(read(160, True), {"native_log": [{"kind": "walk", "x": -2, "y": 8}]})
            append(b"".join(b"[09:25:17] Script: Walking to 1, %d\n" % y for y in range(70)))
            batch = read(180, True)["native_log"]
            self.assertEqual(len(batch), 64)
            self.assertEqual((batch[0]["y"], batch[-1]["y"]), (6, 69))
            append(b"[09:25:18] Script: Walking to 11, 12\n")
            self.assertIsNone(read(200, False))

    def test_console_storage_and_repairs_only_resolve_names_from_current_item_observations(self):
        logs = self.root / "Log"
        logs.mkdir()
        path = logs / "Legion_Blade_Log.txt"
        path.write_bytes(b"[09:00:00] Blacksmith: Repairing [Outdated]\n")
        reader = self.plugin.GoldLog()
        report = {"at": 100, "server": "Legion", "name": "Blade", "inventory": [{"name": "Bag elixir"}]}
        containers = {
            "equipment": {"size": 13, "items": [{"name": "Jade bow"}]},
            "storage": {"size": 6, "items": [{"name": "Stored shield"}]},
            "guild": {"size": 6, "items": [{"name": "Guild-only item"}]},
        }
        with patch.object(self.plugin, "CONFIG", self.root / "Config" / "Sroster.json"):
            self.assertIsNone(reader.read(str(logs), "fixture", 1, report, console=True, containers=containers))
            with path.open("ab") as stream:
                stream.write(
                    b"[09:00:01] Blacksmith: Entering NPC\n"
                    b"[09:00:02] Blacksmith: Repairing [Jade bow]\r\n"
                    b"[09:00:03] Blacksmith: Repairing [Bag elixir]\n"
                    b"[09:00:04] Blacksmith: Repairing [Jade bow] extra\n"
                    b"[09:00:05] Storage: Entering NPC\n"
                    b"[09:00:06] Storage: Storing item [Bag elixir]\n"
                    b"[09:00:07] Storage: Storing item [Stored shield]\n"
                    b"[09:00:08] Storage: Storing item [Guild-only item]\n"
                    b"[09:00:09] Guild Storage: Storing item [Bag elixir]\n"
                    b"[09:00:10] Storage: Storing [700] gold\n"
                )
            result = reader.read(str(logs), "fixture", 1, {**report, "at": 120},
                                 console=True, containers=containers)
            self.assertEqual(result, {
                "native_log": [
                    {"kind": "blacksmith_enter"},
                    {"kind": "repair_item", "label": "Jade bow"},
                    {"kind": "repair_item", "label": None},
                    {"kind": "storage_enter"},
                    {"kind": "store_item", "label": "Bag elixir"},
                    {"kind": "store_item", "label": "Stored shield"},
                    {"kind": "store_item", "label": None},
                    {"kind": "gold_deposit", "amount": 700},
                ],
                "storage_deposit": {"from_at": 100, "amount": 700},
            })

    def test_fast_console_retries_one_scoped_batch_without_advancing_gold_history(self):
        plugin = self.plugin
        logs = self.root / "Log"
        logs.mkdir()
        path = logs / "Legion_Blade_Log.txt"
        path.write_bytes(b"[09:00:00] Picked 889 gold\n")
        config_dir = self.root / "Config"
        config_dir.mkdir()
        (config_dir / "credential").write_text(self.token)
        source = (str(logs), plugin.game_epoch)
        report = {"server": "Legion", "name": "Blade", "at": 100,
                  "game_session": plugin.game_session_id(plugin.game_epoch)}
        with patch.object(plugin, "CONFIG", config_dir / "Sroster.json"), \
             patch.object(plugin.time, "time", return_value=101) as clock, \
             patch.object(plugin, "post") as post:
            scope = plugin.event_scope(self.config, "Legion", "Blade", 17)
            plugin.last_confirmed_game_frame = plugin.active_game_frame = (scope, 100)
            self.assertIsNone(plugin.gold_log.read(source[0], scope, source[1], report, console=True))
            publisher = plugin.NativeConsolePublisher()
            publisher.accept(scope, source, report, {}, True)
            initial_frame = publisher.frame
            with path.open("ab") as stream:
                stream.write(b"[09:00:01] Picked 25 gold\n[09:00:01] Private chat stays local\n"
                             b"[09:00:01] Stuck: Attempting to move out of obstacle\n"
                             b"[09:00:01] Script: Teleporting\n")
            post.side_effect = OSError("reply lost")
            publisher.publish(self.config, initial_frame)
            sent = post.call_args.args[1]
            self.assertEqual(post.call_args.args[2:], ("telemetry/console", scope[-1]))
            self.assertEqual(sent["entries"], [{"kind": "gold_pickup", "amount": 25}])
            self.assertEqual(sent["at"], 100)
            self.assertEqual(sent["game_session"], report["game_session"])

            next_report = dict(report, at=120)
            plugin.active_game_frame = (scope, 120)
            publisher.publish(self.config, initial_frame)
            post.assert_called_once()
            self.assertEqual(plugin.gold_log.read(str(logs), scope, source[1], next_report, console=False),
                             {"gold_pickup": {"from_at": 100, "amount": 25}})
            plugin.last_confirmed_game_frame = (scope, 120)
            publisher.accept(scope, source, next_report, {}, True, navigation=True, script_teleport=True)
            self.assertIs(publisher.frame.capture, initial_frame.capture)
            with path.open("ab") as stream:
                stream.write(b"[09:00:22] Gained 15 experience and 0 SP experience\n"
                             b"[09:00:23] Stuck: Attempting to move out of obstacle\r\n"
                             b"[09:00:24] Stuck: Attempting to move out of obstacle extra text\n"
                             b"[09:00:25] Plugin: Stuck: Attempting to move out of obstacle\n"
                             b"[09:00:26] Script: Teleporting\r\n"
                             b"[09:00:27] Script: Teleporting to arbitrary text\n"
                             b"[09:00:28] Plugin: Script: Teleporting\n")
            clock.return_value = 121
            post.side_effect = None
            publisher.publish(self.config, publisher.frame)
            self.assertEqual(post.call_args.args[1], dict(sent, at=120))
            post.side_effect = OSError("reply lost")
            publisher.publish(self.config, publisher.frame)
            navigation_batch = post.call_args.args[1]
            gain = {"kind": "experience_gain", "amount": 15, "sp": 0}
            obstacle = {"kind": "movement_obstacle"}
            self.assertEqual(navigation_batch["entries"], [gain, obstacle, {"kind": "script_teleport"}])
            self.assertNotEqual(navigation_batch["batch_id"], sent["batch_id"])
            publisher.accept(scope, source, next_report, {}, True, navigation=True)
            publisher.publish(self.config, publisher.frame)
            self.assertEqual(post.call_args.args[1], dict(navigation_batch, entries=[gain, obstacle]))
            publisher.accept(scope, source, next_report, {}, True)
            post.side_effect = None
            publisher.publish(self.config, publisher.frame)
            self.assertEqual(post.call_args.args[1], dict(navigation_batch, entries=[gain]))
            plugin.game_epoch += 1
            publisher.publish(self.config, publisher.frame)
            self.assertEqual(post.call_count, 5)
            publisher.accept(scope, source, next_report, {}, False)
            self.assertFalse(publisher.active(scope, source))

    def test_console_plugin_lifecycle_checks_the_reporter_and_resolves_known_names(self):
        logs = self.root / "Log"
        logs.mkdir()
        plugins = self.root / "Plugins"
        plugins.mkdir()
        (plugins / "DiskPlugin.py").write_text("# Local filename fixture")
        path = logs / "Legion_Blade_Log.txt"
        path.write_bytes(b"")
        reader = self.plugin.GoldLog()
        report = {"at": 100, "server": "Legion", "name": "Blade"}
        with patch.object(self.plugin, "CONFIG", self.root / "Config" / "Sroster.json"):
            self.assertIsNone(reader.read(str(logs), "fixture", 1, report, console=True))
            with path.open("ab") as stream:
                stream.write(b"[09:25:01] Plugin: [DiskPlugin] v1.2.03 loaded (Python 3.8.10)\n"
                             b"[09:25:02] Plugin: [Embedded Agent] Connected for legion/BLADE\n"
                             b"[09:25:03] Plugin: [Unknown] Connected for Other/Blade\n"
                             b"[09:25:04] Plugin: [Unknown] Connected for Legion/Another\n"
                             b"[09:25:05] Plugin: [Unknown] v1.0 loaded (Python v3.8.10)\n"
                             b"[09:25:06] Plugin: [Invalid/Path] v1.0 loaded (Python 3.8.10)\n"
                             b"[09:25:07] Plugin: [DiskPlugin] v1.0 loaded (unqualified runtime)\n"
                             b"[09:25:08] Plugin: [DiskPlugin] Arbitrary message\n")
            result = reader.read(str(logs), "fixture", 1, {**report, "at": 120}, console=True,
                                 plugin_names=["Embedded Agent"])
        self.assertEqual(result, {"native_log": [
            {"kind": "plugin_loaded", "label": "DiskPlugin", "version": "1.2.03", "python_version": "3.8.10"},
            {"kind": "plugin_connected", "label": "Embedded Agent"},
            {"kind": "plugin_loaded", "label": None, "version": "1.0", "python_version": "3.8.10"},
        ]})

    def test_saved_profile_exports_only_cataloged_gameplay_scalars_from_the_active_file(self):
        fields = json.loads((Path(__file__).resolve().parents[2]/"backend/src/protection-fields.json").read_text())
        existing = {key for names in self.plugin.PROTECTION_FIELDS.values() for key in names}
        extra = {
            prefix + key: "toggle" if rule is None else rule
            for prefix, rules in self.plugin.PROTECTION_SCALAR_FIELDS.items()
            for key, rule in rules.items()
        }
        self.assertEqual(existing | extra.keys(), {f["key"] for f in fields})
        self.assertEqual(extra, {
            f["key"]: f["max"] if "max" in f else f["unit"] for f in fields if f["key"] not in existing
        })
        filename="Legion_Blade.Hunt.json"
        path=self.root/filename
        raw={"AutoPotions":{"UseHP":True,"HPUsePercent":80.5,"HPUseDelay":1000,"SitMP":"private","UseMP":2,"MPSitPercent":101,"Unknown":"private"},"Chat":{"Name":"private"},
             "Town":{"Return":{"Death":False,"HPReturnAmount":55,"ReturnPartyLessThanAmount":9,"Inventory":1,"ReturnAtTime":"private"}},
             "Stat Points":{"Add":True,"Str":2,"Int":-1}}
        path.write_text(json.dumps(raw),encoding="utf-8-sig")
        selected={"UseHP":True,"HPUsePercent":80.5,"HPUseDelay":1000,"return.Death":False,"return.HPReturnAmount":55,"stat.Add":True,"stat.Str":2}
        self.assertEqual(self.plugin.protection_fields(self.plugin.read_native_profile(str(path), filename)), selected)
        self.assertIsNone(self.plugin.read_native_profile(str(path), "Legion_Bard.Hunt.json"))
        with tempfile.TemporaryDirectory() as other:
            outside=Path(other)/filename
            outside.write_text(json.dumps(raw))
            self.assertIsNone(self.plugin.read_native_profile(str(outside), filename))
        data=self.plugin.collect(self.plugin.get_character_data())
        data["profile"]="Hunt"
        with patch.object(self.plugin,"post") as post, patch.object(self.plugin.time,"monotonic",return_value=101) as clock:
            self.plugin.publish(self.config,data,{},protection=(str(path),filename))
            clock.return_value = 121
            self.plugin.publish(self.config,data,{},protection=(str(path),filename))
            path.write_text("incomplete")
            clock.return_value = 141
            self.plugin.publish(self.config,data,{},protection=(str(path),filename))
            frames=[call.args[1] for call in post.call_args_list if len(call.args)>=3 and call.args[2]=="protection"]
            self.assertEqual([frame["values"] for frame in frames],[selected,None])
            self.assertNotIn("private",json.dumps(frames))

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
        scope = self.plugin.event_scope(cfg, me["server"], me["name"], self.plugin.get_character_data()["account_id"])
        session = (scope, self.plugin.game_epoch)
        self.plugin.active_game_frame = (scope, int(time.time()))
        cmd = {**me, "id": str(uuid4()), "action": "stop_bot", "expires": int(time.time()) + 40,
               "_local_session": session}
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
            self.assertEqual(worker.call_args.kwargs["kwargs"]["expected_credential"], scope[-1])
            self.plugin.CONFIG.write_text(json.dumps(self.config))
            self.plugin.pending.put((cfg, me, cmd))
            self.plugin.handle_command()
            self.plugin.stop_bot.assert_called_once()

    def test_claimed_start_and_stop_cannot_cross_game_login_or_account_changes(self):
        from uuid import uuid4
        plugin = self.plugin
        me = plugin.get_character_data()
        target = {"name": me["name"], "server": me["server"]}
        cfg = {**self.config, "command_characters": [target]}
        plugin.CONFIG.write_text(json.dumps(cfg))
        scope = plugin.event_scope(cfg, me["server"], me["name"], me["account_id"])
        session = (scope, plugin.game_epoch)
        plugin.active_game_frame = (scope, int(time.time()))
        with patch.object(plugin, "post") as post, patch.object(plugin.threading, "Thread") as worker:
            def claim(action):
                cmd = {**target, "action": action, "id": str(uuid4()), "expires": int(time.time()) + 30}
                post.return_value = {"command": cmd}
                plugin.poll_command(cfg, target, session)
                post.assert_called_with(cfg, {**target, "game_session": plugin.game_session_id(session[1]),
                                             "authorize_dispatch": True},
                                        "commands/next", expected_credential=scope[-1])

            claim("start_bot")
            plugin.game_epoch += 1
            plugin.handle_command()
            plugin.start_bot.assert_not_called()
            self.assertFalse(worker.call_args.kwargs["args"][-1])

            plugin.game_epoch = session[1]
            claim("stop_bot")
            plugin.get_character_data.return_value = {**me, "account_id": me["account_id"] + 1}
            replacement = plugin.event_scope(cfg, me["server"], me["name"], me["account_id"] + 1)
            plugin.active_game_frame = (replacement, int(time.time()))
            plugin.handle_command()
            plugin.stop_bot.assert_not_called()
            self.assertFalse(worker.call_args.kwargs["args"][-1])
            self.assertEqual(worker.call_args.kwargs["kwargs"]["expected_credential"], scope[-1])

            plugin.get_character_data.return_value = me
            plugin.active_game_frame = (scope, int(time.time()))
            claim("start_bot")
            plugin.handle_command()
            plugin.start_bot.assert_called_once_with()
            self.assertTrue(worker.call_args.kwargs["args"][-1])

            claim("stop_bot")
            (self.root / "credential").write_text("sroster_" + "b" * 43)
            plugin.handle_command()
            plugin.stop_bot.assert_not_called()
            self.assertFalse(worker.call_args.kwargs["args"][-1])
            self.assertEqual(worker.call_args.kwargs["kwargs"]["expected_credential"], scope[-1])

    def test_native_dispatch_waits_for_fresh_one_time_authorization(self):
        from uuid import uuid4
        plugin = self.plugin
        me = plugin.get_character_data()
        target = {"name": me["name"], "server": me["server"]}
        cfg = {**self.config, "command_characters": [target]}
        plugin.CONFIG.write_text(json.dumps(cfg))
        scope = plugin.event_scope(cfg, me["server"], me["name"], me["account_id"])
        session = (scope, plugin.game_epoch)
        plugin.active_game_frame = (scope, int(time.time()))

        with patch.object(plugin.threading, "Thread") as worker, patch.object(plugin, "post") as post:
            def begin():
                command = {**target, "action": "start_bot", "id": str(uuid4()), "expires": int(time.time()) + 30,
                           "_local_session": session, "authorize_dispatch": True}
                plugin.pending.put_nowait((cfg, target, command))
                plugin.handle_command()
                plugin.start_bot.assert_not_called()
                self.assertIs(worker.call_args.kwargs["target"], plugin.authorize_command)
                worker.call_args.kwargs["target"](*worker.call_args.kwargs["args"])
                post.assert_called_with(cfg, {**target, "game_session": plugin.game_session_id(session[1])},
                                        f"commands/{command['id']}/authorize", expected_credential=scope[-1])

            post.side_effect = plugin.error.HTTPError(None, 403, "permission changed", None, None)
            begin()
            self.assertTrue(plugin.pending.empty())
            plugin.handle_command()
            plugin.start_bot.assert_not_called()

            post.side_effect = None
            post.return_value = None
            with patch.object(plugin.time, "monotonic", return_value=100):
                begin()
            with patch.object(plugin.time, "monotonic", return_value=100 + plugin.COMMAND_AUTHORIZATION_SECONDS):
                plugin.handle_command()
            plugin.start_bot.assert_not_called()
            self.assertFalse(worker.call_args.kwargs["args"][-1])

            begin()
            plugin.handle_command()
            plugin.handle_command()
            plugin.start_bot.assert_called_once_with()
            self.assertTrue(worker.call_args.kwargs["args"][-1])

    def test_radius_changes_only_for_the_opted_in_character_and_unchanged_camp(self):
        from uuid import uuid4
        me = {"name": "Blade", "server": "Legion"}
        expected = {"profile":"Default","camp":"Field","camp_region":65519,"camp_x":129.25,"camp_y":-5,"radius":35}
        cmd = {**me,"id":str(uuid4()),"action":"set_training_radius","parameters":{"radius":36.0,"expected":expected},"expires":int(time.time())+30}
        def run(entry, command):
            cfg = {**self.config,"command_characters":[entry]}
            self.plugin.CONFIG.write_text(json.dumps(cfg))
            scope = self.plugin.event_scope(cfg, me["server"], me["name"], self.plugin.get_character_data()["account_id"])
            self.plugin.active_game_frame = (scope, int(time.time()))
            self.plugin.pending.put((cfg, me, {"_local_session": (scope, self.plugin.game_epoch), **command}))
            self.plugin.handle_command()
        with patch.object(self.plugin.phBot, "set_training_radius",create=True,return_value=True) as native, patch.object(self.plugin.threading,"Thread") as worker:
            opt_in = {**me,"settings":["training_radius"]}
            run(me,cmd)
            run({**opt_in,"name":"Other"},cmd)
            run(opt_in,{**cmd,"parameters":{"expected":{**expected,"radius":34},"radius":36}})
            run(opt_in,{**cmd,"parameters":{"expected":{**expected,"profile":"Other"},"radius":36}})
            run(opt_in, {**cmd, "_local_session": None})
            native.assert_not_called()
            run(opt_in,cmd)
            native.assert_called_once_with(36.0)
            self.assertTrue(worker.call_args.kwargs["args"][-1])
            self.plugin.get_profile.return_value = ""
            self.plugin.get_training_area.return_value["name"] = ""
            run(opt_in,{**cmd,"parameters":{"expected":{**expected,"profile":"","camp":None},"radius":37}})
            native.assert_called_with(37.0)

    def test_ordinary_town_return_requires_native_use_debit_and_teleport_in_one_login(self):
        from uuid import uuid4

        plugin = self.plugin
        me = plugin.get_character_data()
        me["locale"] = 22
        reporter = {"server": me["server"], "name": me["name"]}
        config = {**self.config, "command_characters": [{**reporter, "actions": ["return_to_town"]}]}
        plugin.CONFIG.write_text(json.dumps(config))
        scope = plugin.event_scope(config, me["server"], me["name"], me["account_id"])
        plugin.active_game_frame = (scope, int(time.time()))
        slots = plugin.get_inventory()["items"]
        origin = {"region": 25001, "x": 6410, "y": 970, "z": 0}
        destination = {"region": 25000, "x": 6337, "y": 961, "z": 0}

        def enqueue():
            command = {**reporter, "id": str(uuid4()), "action": "return_to_town",
                       "observe_return_arrival": True, "expires": int(time.time()) + 50,
                       "_local_session": (scope, plugin.game_epoch)}
            slots[14] = {"servername": plugin.ORDINARY_RETURN_SCROLL, "quantity": 2}
            position.return_value = origin
            plugin.pending.put((config, reporter, command))
            plugin.handle_command()
            return command["id"]

        with patch.object(plugin.phBot, "get_position", create=True) as position, \
             patch.object(plugin.phBot, "use_return_scroll", create=True, return_value=True) as native, \
             patch.object(plugin.threading, "Thread") as worker:
            command = enqueue()
            worker.assert_not_called()
            plugin.teleported()
            position.return_value = destination
            # An unrelated slot, refusal and malformed success cannot prove an ordinary scroll debit.
            for use in (b"\x01\x0d\x01\x00\xec\x08", b"\x02\x0e\x00", b"\x01\x0e"):
                plugin.observe_town_scroll_use(plugin.active_game_frame, use)
            plugin.check_town_arrival()
            worker.assert_not_called()
            plugin.observe_town_scroll_use(plugin.active_game_frame, b"\x01\x0e\x01\x00\xec\x08")
            plugin.check_town_arrival()
            worker.assert_not_called()
            slots[14]["quantity"] = 1
            plugin.check_town_arrival()
            plugin.check_town_arrival()
            worker.assert_called_once()
            self.assertEqual(worker.call_args.kwargs["args"][2:], (command, True))
            self.assertTrue(worker.call_args.kwargs["kwargs"]["arrival_observed"])

            worker.reset_mock()
            command = enqueue()
            plugin.town_arrival = plugin.town_arrival._replace(deadline=0)
            plugin.check_town_arrival()
            self.assertEqual(worker.call_args.kwargs["args"][2:], (command, True))
            self.assertFalse(worker.call_args.kwargs["kwargs"]["arrival_observed"])

            worker.reset_mock()
            enqueue()
            plugin.game_epoch += 1
            plugin.check_town_arrival()
            worker.assert_not_called()
            self.assertIsNone(plugin.town_arrival)
            self.assertEqual(native.call_count, 3)

    def test_travel_actions_require_explicit_native_scope_and_disconnect_confirmation(self):
        from uuid import uuid4
        me = {"server": "Legion", "name": "Blade"}
        config = {**self.config, "command_characters": [dict(me)]}
        scope = self.plugin.event_scope(config, "Legion", "Blade", 17)
        self.plugin.active_game_frame = (scope, int(time.time()))
        def run(action, session=None):
            cmd = {**me, "id":str(uuid4()), "action":action, "expires":int(time.time())+50,
                   "_local_session": session or (scope, self.plugin.game_epoch)}
            self.plugin.CONFIG.write_text(json.dumps(config))
            self.plugin.pending.put((config, me, cmd))
            self.plugin.handle_command()
            return cmd["id"]
        with patch.object(self.plugin.phBot, "use_return_scroll", create=True, return_value=False) as scroll, \
             patch.object(self.plugin.phBot, "disconnect", create=True, return_value=None) as disconnect, \
             patch.object(self.plugin.threading,"Thread") as worker:
            run("return_to_town")
            run("disconnect")
            scroll.assert_not_called()
            disconnect.assert_not_called()
            config["command_characters"][0]["actions"] = ["return_to_town"]
            run("return_to_town", (scope, self.plugin.game_epoch + 1))
            scroll.assert_not_called()
            run("return_to_town")
            self.assertFalse(worker.call_args.kwargs["args"][-1])
            scroll.return_value = True
            run("return_to_town")
            self.assertTrue(worker.call_args.kwargs["args"][-1])
            run("disconnect")
            disconnect.assert_not_called()
            config["command_characters"][0]["actions"] = ["disconnect"]
            worker.reset_mock()
            waiting = run("disconnect")
            disconnect.assert_called_once_with()
            worker.assert_not_called()
            self.plugin.disconnected()
            self.plugin.disconnected()
            self.assertEqual(worker.call_count,1)
            self.assertEqual(worker.call_args.kwargs["args"][2:],(waiting,True))
            self.assertEqual(worker.call_args.kwargs["kwargs"]["expected_credential"],scope[-1])
            self.plugin.joined_game()
            self.plugin.active_game_frame=(scope,int(time.time()))
            worker.reset_mock()
            run("disconnect")
            self.plugin.connected()
            self.plugin.disconnected()
            worker.assert_not_called()

    def test_reverse_checks_current_scrolls_destinations_and_session_before_using_native_api(self):
        from uuid import uuid4
        me = {"server": "Legion", "name": "Blade"}
        entry = {**me, "reverse_party": True, "reverse_places": ["Hotan", "Jangan"]}
        config = {**self.config, "command_characters": [entry]}
        scope = self.plugin.event_scope(config, "Legion", "Blade", 17)
        self.plugin.active_game_frame = (scope, int(time.time()))
        inventory = self.plugin.get_inventory.return_value["items"]
        inventory[14] = {"name": "Localized scroll", "servername": self.plugin.REVERSE_SCROLL, "quantity": 3}
        inventory[15] = {"servername": "ITEM_ETC_SCROLL_RETURN_02", "quantity": 7}
        party = self.plugin.get_party.return_value
        party[2].update(player_id=0, hp_percent=7)
        party[3] = {"name": "Down", "hp_percent": 0}

        def run(mode, *, count=3, epoch=None, **target):
            command = {**me, "id": str(uuid4()), "action": "reverse_return", "expires": int(time.time()) + 50,
                       "_local_session": (scope, self.plugin.game_epoch if epoch is None else epoch),
                       "parameters": {"mode": mode, "expected_scrolls": count, **target}}
            self.plugin.CONFIG.write_text(json.dumps(config))
            self.plugin.pending.put((config, me, command))
            self.plugin.handle_command()
            self.assertEqual(worker.call_args.kwargs["kwargs"]["expected_credential"], scope[-1])
            return worker.call_args.kwargs["args"][-1]

        with patch.object(self.plugin.phBot, "reverse_return", create=True, return_value=False) as native, \
             patch.object(self.plugin.threading, "Thread") as worker:
            self.assertEqual(self.plugin.reverse_options(config, me), {})
            self.assertFalse(run("last_return"))
            entry["actions"] = ["reverse_return"]
            self.assertEqual(self.plugin.reverse_options(config, me),
                             {"reverse_scrolls": 3, "reverse_busy": False,
                              "reverse_party_targets": ["Bard"], "reverse_places": ["Hotan", "Jangan"]})
            self.assertFalse(run("last_return", epoch=self.plugin.game_epoch + 1))
            self.assertFalse(run("last_return", count=7))
            self.assertFalse(run("last_death", target="Hotan"))
            self.assertFalse(run("party_member", target="Down"))
            self.assertFalse(run("place", target="Samarkand"))
            native.assert_not_called()
            self.assertFalse(run("last_return"))
            native.assert_called_with(0, "")
            self.assertFalse(run("last_death"))
            native.assert_called_with(1, "")
            self.assertFalse(run("party_member", target="Bard"))
            native.assert_called_with(2, "Bard")
            native.return_value = True
            self.assertTrue(run("place", target="Hotan"))
            native.assert_called_with(3, "Hotan")
            self.assertTrue(self.plugin.reverse_options(config, me)["reverse_busy"])
            self.assertFalse(run("last_return"))
            self.assertEqual(native.call_count, 4)
            self.plugin.next_reverse = 0
            del party[2]
            self.assertFalse(run("party_member", target="Bard"))
            inventory[14]["quantity"] = 2
            self.assertFalse(run("place", target="Hotan"))
            self.assertEqual(native.call_count, 4)

    def test_reverse_scroll_count_uses_native_codes_and_only_configured_verified_variants(self):
        regular = self.plugin.REVERSE_SCROLL
        event = "ITEM_EVENT_REVERSE_RETURN_SCROLL"
        rental = "ITEM_EVENT_RENT_REVERSE_RETURN_SCROLL"
        certificate = "ITEM_QNO_WC_FERRY2_1_01"
        native = {code: {"servername": code, "tid1": 3, "tid2": 3, "tid3": 3}
                  for code in [regular, event, rental, certificate]}
        models = {1: native[regular], 2: native[event]}
        start = self.plugin.BAG_START
        items = [None] * start + [
            {"model": 1, "name": "Localized standard", "quantity": 2},
            {"model": 2, "name": "Localized event", "quantity": 3},
            {"servername": rental, "name": "Reverse Return Scroll", "quantity": 4},
            {"servername": certificate, "name": "Reverse Return Scroll", "quantity": 20},
            {"servername": "ITEM_ETC_SCROLL_RETURN_02", "name": "Reverse Return Scroll", "quantity": 20},
            {},
        ]
        items[0] = {"servername": regular, "quantity": 31}
        bag = {"size": len(items), "items": items}
        self.plugin.get_inventory.return_value = bag
        with patch.object(self.plugin.phBot, "get_item", side_effect=models.get, create=True), \
             patch.object(self.plugin.phBot, "get_item_string", side_effect=native.get, create=True):
            self.assertEqual(self.plugin.reverse_scroll_count({}), 2)
            entry = {"reverse_scroll_codes": [event, rental, regular, event]}
            self.assertEqual(self.plugin.reverse_scroll_count(entry), 9)
            native[event] = {**native[event], "tid3": 2}
            self.assertIsNone(self.plugin.reverse_scroll_count(entry))
            self.assertEqual(self.plugin.reverse_scroll_count({}), 2)
            self.assertIsNone(self.plugin.reverse_scroll_count({"reverse_scroll_codes": ["Unknown"]}))
            self.assertIsNone(self.plugin.reverse_scroll_count({"reverse_scroll_codes": "invalid"}))
            items[start]["quantity"] = True
            self.assertIsNone(self.plugin.reverse_scroll_count({}))
            items[start]["quantity"] = 2**32 - 1
            items[-1] = {"servername": regular, "quantity": 1}
            self.assertIsNone(self.plugin.reverse_scroll_count({}))
            items[start] = {"model": 50, "name": "Reverse Return Scroll", "quantity": 1}
            self.assertIsNone(self.plugin.reverse_scroll_count({}))
            bag["items"] = items[:-1]
            self.assertIsNone(self.plugin.reverse_scroll_count({}))
            bag["items"] = [{}] * bag["size"] + [{"servername": regular, "quantity": 99}]
            self.assertEqual(self.plugin.reverse_scroll_count({}), 0)

    def test_reverse_places_join_native_id_and_zone_and_recheck_eligibility_at_dispatch(self):
        config_dir = self.root / "Config"
        config_dir.mkdir()
        (config_dir / "credential").write_text(self.token)
        self.plugin.CONFIG = config_dir / "Sroster.json"
        data_dir = self.root / "Data"
        data_dir.mkdir()
        source = self.root / "refoptionalteleport.txt"
        with closing(sqlite3.connect(data_dir / "Game.db3")) as db, db:
            db.execute("CREATE TABLE reverseteleport (id INTEGER PRIMARY KEY, zone TEXT, name TEXT)")
            db.executemany("INSERT INTO reverseteleport VALUES (?, ?, ?)", [
                (1, "ZONE_WEST", "West Gate"), (2, "ZONE_CAVE", "Cave Floor"),
                (3, "ZONE_DISABLED", "Old Ruins"), (4, "ZONE_OTHER", "Another World"),
                (5, "ZONE_WRONG", "Wrong Zone"), (6, "ZONE_LEFT", "Similar"),
                (7, "ZONE_RIGHT", "similar"), (8, "ZONE_PARAM", "Special Requirement"),
                (9, "ZONE_EAST", "East Gate"), (10, "ZONE_ABSENT", "Missing Row"),
            ])

        def row(native_id, zone, *, service=1, world=1, low=0, high=0, param=-1):
            return "\t".join(map(str, (service, native_id, "xxx", zone, 25000, 16, 0, 16,
                                        world, -1, 1, low, high, param, "xxx", -1, "xxx", -1, "xxx")))

        other_rows = [row(2, "ZONE_CAVE", low=50, high=80), row(3, "ZONE_DISABLED", service=0),
                      row(4, "ZONE_OTHER", world=2), row(5, "ZONE_MISMATCH"), row(6, "ZONE_LEFT"),
                      row(7, "ZONE_RIGHT", service=0), row(8, "ZONE_PARAM", param=2), row(9, "ZONE_EAST")]

        def write_source(west_enabled):
            rows = [*other_rows, row(1, "ZONE_WEST", service=int(west_enabled))]
            source.write_text("\n".join(rows), encoding="utf-16")

        me = {**self.plugin.get_character_data(), "locale": self.plugin.VSRO}
        entry = {"server": me["server"], "name": me["name"], "actions": ["reverse_return"]}
        config = {**self.config, "command_characters": [entry], "teleport_catalogs": {"Legion": "Game.db3"},
                  "reverse_place_files": {"Legion": str(source)}}
        game = self.plugin.event_scope(config, me["server"], me["name"], me["account_id"])
        self.plugin.active_game_frame = (game, int(time.time()))
        self.plugin.get_inventory.return_value["items"][14] = {"servername": self.plugin.REVERSE_SCROLL, "quantity": 1}
        cmd = {"id": "cb7716cf-2a67-4960-a475-60d613c95a48", "expires": int(time.time()) + 60,
               "_local_session": (game, self.plugin.game_epoch),
               "parameters": {"mode": "place", "target": "West Gate", "expected_scrolls": 1}}

        with patch.object(self.plugin.phBot, "reverse_return", create=True, return_value=False) as native:
            write_source(True)
            self.assertEqual(self.plugin.reverse_options(config, me)["reverse_places"],
                             ["West Gate", "Cave Floor", "East Gate"])
            cave = self.plugin.reverse_destination_point("-32767", "1115", "-935", "20")
            self.assertEqual(cave, (32769, -24272.5, -93.5, 2.0))
            self.assertTrue(self.plugin.near_travel_position((32769, -24272.5, -93.5, 2.0), cave))
            self.assertFalse(self.plugin.near_travel_position((32770, -24272.5, -93.5, 2.0), cave))
            for level, expected in [(49, False), (50, True), (80, True), (81, False)]:
                places = self.plugin.reverse_options(config, {**me, "level": level})["reverse_places"]
                self.assertEqual("Cave Floor" in places, expected)
            self.assertNotIn("reverse_places", self.plugin.reverse_options(config, {**me, "locale": 18}))
            self.assertIsNone(self.plugin.native_reverse_places(config, {**me, "server": "legion"}))
            self.assertFalse(self.plugin.use_reverse(config, me, cmd))
            native.assert_called_once_with(3, "West Gate")

            native.reset_mock()
            write_source(False)
            self.assertFalse(self.plugin.use_reverse(config, me, cmd))
            native.assert_not_called()
            source.write_text(row(9, "ZONE_EAST", service=0), encoding="utf-16")
            self.assertEqual(self.plugin.reverse_options(config, me)["reverse_places"], [])
            source.write_text("unrecognized schema", encoding="utf-16")
            self.assertNotIn("reverse_places", self.plugin.reverse_options(config, me))
            source.unlink()
            self.assertNotIn("reverse_places", self.plugin.reverse_options(config, me))

            entry["reverse_places"] = ["Verified override"]
            write_source(True)
            self.assertEqual(self.plugin.reverse_options(config, me)["reverse_places"], ["Verified override"])
            entry["reverse_places"] = []
            self.assertEqual(self.plugin.reverse_options(config, me)["reverse_places"], [])

            del entry["reverse_places"]
            native.return_value = True
            outside = {"region": 25000, "x": 6380, "y": 970, "z": 0}
            at_place = {"region": 25000, "x": 6337.6, "y": 961.6, "z": 0}
            items = self.plugin.get_inventory.return_value["items"]
            with patch.object(self.plugin.phBot, "get_position", create=True, return_value=outside) as position, \
                 patch.object(self.plugin.threading, "Thread") as thread:
                self.assertIsNone(self.plugin.use_reverse(config, me, cmd))
                self.plugin.check_reverse_arrival()
                thread.assert_not_called()
                self.plugin.teleported()
                position.return_value = {**at_place, "z": 9}
                items[14] = None
                self.plugin.check_reverse_arrival()
                thread.assert_not_called()
                position.return_value = at_place
                items[14] = {"servername": self.plugin.REVERSE_SCROLL, "quantity": 1}
                self.plugin.check_reverse_arrival()
                thread.assert_not_called()
                items[14] = None
                self.plugin.check_reverse_arrival()
                self.plugin.check_reverse_arrival()
                thread.assert_called_once()
                self.assertEqual(thread.call_args.kwargs["args"][2:], (cmd["id"], True))
                self.assertEqual(thread.call_args.kwargs["kwargs"],
                                 {"expected_credential": game[-1], "arrival_observed": True})

                thread.reset_mock()
                self.plugin.next_reverse = 0
                items[14] = {"servername": self.plugin.REVERSE_SCROLL, "quantity": 1}
                position.return_value = outside
                self.assertIsNone(self.plugin.use_reverse(config, me, cmd))
                self.plugin.reverse_arrival = self.plugin.reverse_arrival._replace(deadline=0)
                self.plugin.check_reverse_arrival()
                thread.assert_called_once()
                self.assertFalse(thread.call_args.kwargs["kwargs"]["arrival_observed"])

                thread.reset_mock()
                self.plugin.next_reverse = 0
                self.assertIsNone(self.plugin.use_reverse(config, me, cmd))
                self.plugin.game_epoch += 1
                self.plugin.check_reverse_arrival()
                self.assertIsNone(self.plugin.reverse_arrival)
                thread.assert_not_called()

    def test_party_reverse_confirms_only_the_same_member_at_a_changed_outdoor_position(self):
        plugin = self.plugin
        me = {**plugin.get_character_data(), "locale": plugin.VSRO}
        plugin.get_character_data.return_value = me
        entry = {"server": me["server"], "name": me["name"], "actions": ["reverse_return"], "reverse_party": True}
        config = {**self.config, "command_characters": [entry]}
        scope = plugin.event_scope(config, me["server"], me["name"], me["account_id"])
        plugin.active_game_frame = (scope, int(time.time()))
        inventory = plugin.get_inventory.return_value["items"]
        scroll = {"servername": plugin.REVERSE_SCROLL, "quantity": 1}
        inventory[14] = scroll
        member = {"name": "Bard", "player_id": 0, "hp_percent": 8, "x": 0, "y": 0}
        party = {2: member}
        plugin.get_party.return_value = party
        origin = {"region": 25001, "x": 6600, "y": 965, "z": 5}
        arrival = {"region": 25000, "x": 6340, "y": 965, "z": 5}
        cmd = {"id": str(uuid4()), "expires": int(time.time()) + 60, "observe_party_reverse_arrival": True,
               "_local_session": (scope, plugin.game_epoch),
               "parameters": {"mode": "party_member", "target": "Bard", "expected_scrolls": 1}}

        with patch.object(plugin.phBot, "reverse_return", create=True, return_value=True) as native, \
             patch.object(plugin.phBot, "get_position", create=True, return_value=origin) as position, \
             patch.object(plugin.threading, "Thread") as ack:
            party[3] = {**member, "name": "bard"}
            self.assertEqual(plugin.reverse_options(config, me)["reverse_party_targets"], [])
            self.assertFalse(plugin.use_reverse(config, me, cmd))
            native.assert_not_called()
            del party[3]

            self.assertTrue(plugin.use_reverse(config, me, {**cmd, "observe_party_reverse_arrival": False}))
            self.assertIsNone(plugin.reverse_arrival)
            plugin.next_reverse = 0
            self.assertIsNone(plugin.use_reverse(config, me, cmd))
            native.assert_called_with(2, "Bard")
            inventory[14] = None
            position.return_value = arrival
            member.update(player_id=81, x=6342, y=965)
            plugin.check_reverse_arrival()
            ack.assert_not_called()

            plugin.teleported()
            party[3] = party.pop(2)
            plugin.check_reverse_arrival()
            ack.assert_not_called()
            party[2] = party.pop(3)
            position.return_value = {**arrival, "region": 32769}
            plugin.check_reverse_arrival()
            ack.assert_not_called()
            position.return_value = arrival
            member["z"] = 30
            plugin.check_reverse_arrival()
            ack.assert_not_called()
            member.pop("z")
            inventory[14] = scroll
            plugin.check_reverse_arrival()
            ack.assert_not_called()
            inventory[14] = None
            plugin.check_reverse_arrival()
            plugin.check_reverse_arrival()
            ack.assert_called_once()
            self.assertTrue(ack.call_args.kwargs["kwargs"]["arrival_observed"])

            ack.reset_mock()
            plugin.next_reverse = 0
            inventory[14] = scroll
            self.assertTrue(plugin.use_reverse(config, me, cmd))
            self.assertIsNone(plugin.reverse_arrival)  # Already within range at dispatch.
            plugin.next_reverse = 0
            position.return_value = origin
            self.assertIsNone(plugin.use_reverse(config, me, cmd))
            plugin.party_observation.formed()
            plugin.teleported()
            position.return_value = arrival
            inventory[14] = None
            plugin.check_reverse_arrival()
            ack.assert_not_called()
            plugin.reverse_arrival = plugin.reverse_arrival._replace(deadline=0)
            plugin.check_reverse_arrival()
            ack.assert_called_once()
            self.assertFalse(ack.call_args.kwargs["kwargs"]["arrival_observed"])

    def test_leave_party_waits_for_an_empty_native_roster_in_the_same_game(self):
        from uuid import uuid4
        target = {"server": "Legion", "name": "Blade"}
        me = self.plugin.get_character_data()
        entry = {**target, "actions": ["leave_party"]}
        config = {**self.config, "command_characters": [entry]}
        self.plugin.CONFIG.write_text(json.dumps(config))
        scope = self.plugin.event_scope(config, "Legion", "Blade", me["account_id"])
        self.plugin.active_game_frame = (scope, int(time.time()))
        self.plugin.active_config = config
        session = (scope, self.plugin.game_epoch)
        party = self.plugin.get_party.return_value
        party[3] = {"name": "Cleric"}
        with patch.object(self.plugin.phBot, "get_locale", create=True, return_value=22) as locale, \
             patch.object(self.plugin.phBot, "inject_joymax", create=True, return_value=None) as inject, \
             patch.object(self.plugin.threading, "Thread") as worker:
            def options():
                return self.plugin.transition_options(config, me, session)[0]

            def send(revision):
                command = {**target, "action": "leave_party", "id": str(uuid4()), "expires": int(time.time()) + 50,
                           "_local_session": session, "parameters": {"expected_revision": revision}}
                self.plugin.pending.put((config, target, command))
                self.plugin.handle_command()
                return command["id"]

            revision = options()["leave_party_revision"]
            locale.return_value = 18
            self.assertEqual(options(), {})
            locale.return_value = 22
            del party[3]
            self.assertEqual(options()["leave_party_revision"], revision)
            party[7] = {"name": "New"}
            del party[2]
            replacement = options()["leave_party_revision"]
            self.assertNotEqual(replacement, revision)
            send(revision)
            inject.assert_not_called()
            self.assertFalse(worker.call_args.kwargs["args"][-1])
            worker.reset_mock()

            def observe_party(group):
                names = [(member_id, row["name"].encode("ascii")) for member_id, row in party.items()]
                body = struct.pack("<BIIBB", 0xFF, group, 1, 3, len(names))
                for member_id, name in names:
                    body += struct.pack("<BIH", 0x11, member_id, len(name)) + name + struct.pack("<I", 1907)
                self.plugin.party_observation.capture(session, me["name"], self.plugin.PARTY_MATCHED, body)

            observe_party(400)
            reviewed = options()["leave_party_revision"]
            observe_party(400)
            self.assertEqual(options()["leave_party_revision"], reviewed)
            observe_party(401)
            replacement = options()["leave_party_revision"]
            self.assertNotEqual(replacement, reviewed)
            send(reviewed)
            inject.assert_not_called()
            self.assertFalse(worker.call_args.kwargs["args"][-1])
            worker.reset_mock()

            send(replacement)
            inject.assert_called_once_with(0x7061, b"", False)
            self.plugin.party_observation.capture(session, me["name"], self.plugin.PARTY_CREATED, b"")
            self.plugin.get_party.return_value = {}
            self.plugin.check_native_transitions()
            self.assertNotIn("party", self.plugin.native_transitions)
            worker.assert_not_called()
            inject.reset_mock()

            self.plugin.get_party.return_value = party
            replacement = options()["leave_party_revision"]
            waiting = send(replacement)
            inject.assert_called_once_with(0x7061, b"", False)
            self.assertNotIn("leave_party_revision", options())
            self.plugin.get_party.return_value = None
            self.plugin.check_native_transitions()
            worker.assert_not_called()
            self.plugin.get_party.return_value = {}
            self.plugin.check_native_transitions()
            self.plugin.check_native_transitions()
            self.assertEqual(worker.call_count, 1)
            self.assertEqual(worker.call_args.kwargs["args"], (config, target, waiting, True))
            self.assertEqual(worker.call_args.kwargs["kwargs"]["expected_credential"], scope[-1])
            self.assertFalse(options()["party_joined"])

    def test_job_suit_uses_only_an_eligible_item_and_verifies_both_slots(self):
        from uuid import uuid4
        target = {"server": "Legion", "name": "Blade"}
        me = self.plugin.get_character_data()
        config = {**self.config, "command_characters": [{**target, "actions": ["job_suit_on", "job_suit_off"]}]}
        self.plugin.CONFIG.write_text(json.dumps(config))
        scope = self.plugin.event_scope(config, "Legion", "Blade", me["account_id"])
        self.plugin.active_game_frame = (scope, int(time.time()))
        session = (scope, self.plugin.game_epoch)
        slots = self.plugin.get_inventory.return_value["items"]
        suit = {"model": 789, "servername": "ITEM_CH_JOB_FIXTURE", "name": "Fixture suit"}
        slots[8] = {}
        slots[14] = suit
        with patch.object(self.plugin.phBot, "get_locale", create=True, return_value=22), \
             patch.object(self.plugin.phBot, "get_item", create=True, side_effect=lambda model: {
                 "tid1": 1, "tid2": 7 if model == suit["model"] else 6,
                 "servername": suit["servername"] if model == suit["model"] else "OTHER",
             }), patch.object(self.plugin.phBot, "inject_joymax", create=True, return_value=None) as inject, \
             patch.object(self.plugin.threading, "Thread") as worker:
            def options():
                return self.plugin.transition_options(config, me, session)[0]

            def send(action, revision):
                command = {**target, "action": action, "id": str(uuid4()), "expires": int(time.time()) + 50,
                           "_local_session": session, "parameters": {"expected_revision": revision}}
                self.plugin.pending.put((config, target, command))
                self.plugin.handle_command()
                return command["id"]

            self.assertFalse(options()["job_suit_worn"])
            bag = self.plugin.get_inventory.return_value
            actions = self.plugin.enabled_job_suit_actions(config, me)
            complete = self.plugin.complete_inventory_slots(bag)
            self.assertEqual(self.plugin.job_suit_options(me, session, complete, actions)[0], options())
            truncated = self.plugin.complete_inventory_slots({**bag, "items": bag["items"][:8]})
            self.assertEqual(self.plugin.job_suit_options(me, session, truncated, actions), ({}, None))
            self.assertIsNone(self.plugin.job_suit_item({**suit, "servername": "OTHER"}))
            old = options()["job_suit_on_revision"]
            slots[14], slots[15] = None, suit
            send("job_suit_on", old)
            self.assertFalse(worker.call_args.kwargs["args"][-1])
            inject.assert_not_called()
            worker.reset_mock()
            waiting = send("job_suit_on", options()["job_suit_on_revision"])
            inject.assert_called_once_with(0x7034, bytes((0, 15, 8, 0, 0)), False)
            slots[8] = suit
            self.plugin.check_native_transitions()
            worker.assert_not_called()
            slots[15] = {}
            self.plugin.check_native_transitions()
            self.assertEqual(worker.call_args.kwargs["args"], (config, target, waiting, True))
            self.assertTrue(options()["job_suit_worn"])
            off = options()["job_suit_off_revision"]
            slots[14] = slots[15] = {"model": 5, "servername": "OTHER"}
            self.assertNotIn("job_suit_off_revision", options())
            send("job_suit_off", off)
            self.assertFalse(worker.call_args.kwargs["args"][-1])
            slots[15] = {}
            worker.reset_mock()
            send("job_suit_off", options()["job_suit_off_revision"])
            inject.assert_called_with(0x7034, bytes((0, 8, 15, 0, 0)), False)
            self.plugin.game_epoch += 1
            slots[8], slots[15] = None, suit
            self.plugin.check_native_transitions()
            worker.assert_not_called()

    def test_sort_requires_current_character_opt_in_and_reports_slots_after_ack(self):
        from uuid import uuid4

        target = {"server": "Legion", "name": "Blade"}
        config = {**self.config, "command_characters": [{**target, "actions": ["sort_inventory"]}]}
        scope = self.plugin.event_scope(config, "Legion", "Blade", 17)
        self.plugin.active_game_frame = (scope, int(time.time()))

        def run(epoch):
            cmd = {**target, "id": str(uuid4()), "action": "sort_inventory",
                   "expires": int(time.time()) + 50, "_local_session": (scope, epoch)}
            self.plugin.CONFIG.write_text(json.dumps(config))
            self.plugin.pending.put((config, target, cmd))
            with patch.object(self.plugin.threading, "Thread") as acknowledgement:
                self.plugin.handle_command()
                return acknowledgement.call_args.kwargs["args"][-1]

        epoch = self.plugin.game_epoch
        self.assertFalse(self.plugin.action_enabled(config, target, "sort_inventory"))
        self.assertFalse(run(epoch))
        with patch.object(self.plugin.phBot, "sort_inventory", create=True, return_value=False) as sort:
            config["command_characters"][0]["actions"] = []
            self.assertFalse(run(epoch))
            config["command_characters"][0]["actions"] = ["sort_inventory"]
            self.assertFalse(run(epoch + 1))
            sort.assert_not_called()
            self.assertFalse(run(epoch))
            sort.assert_called_once_with()

            slots = self.plugin.get_inventory()["items"]
            slots[15] = {"name": "Elixir", "quantity": 3}
            before = self.plugin.collect(self.plugin.get_character_data())
            sort.return_value = True
            self.assertTrue(run(epoch))
            accepted = self.plugin.collect(self.plugin.get_character_data())
            self.assertEqual(accepted["inventory"], before["inventory"])
            slots[13], slots[15] = slots[15], slots[13]
            after = self.plugin.collect(self.plugin.get_character_data())
            self.assertEqual([(i["slot"], i["name"], i["quantity"]) for i in after["inventory"]],
                             [(13, "Elixir", 3), (15, "HP potion", 19)])
            self.assertEqual(after["weapon"], before["weapon"])

    def test_profile_commands_require_existing_local_choices_and_the_expected_live_profile(self):
        target = {"server": "Legion", "name": "Blade"}
        config = {**self.config, "command_characters": [{**target, "settings": ["profile"]}]}
        active = self.root / "Legion_Blade.Camp.json"
        for name in ("Legion_Blade.json", active.name, "Legion_Blade.Town.json", "Legion_Wizard.Other.json"):
            (self.root / name).write_text("fixture contents are never needed")
        self.plugin.get_profile.return_value = "Camp"
        live = self.plugin.get_character_data()
        scope = self.plugin.event_scope(config, "Legion", "Blade", 17)
        self.plugin.active_game_frame = (scope, int(time.time()))
        cmd = {"parameters": {"expected_profile": "Camp", "profile": "Town"},
               "_local_session": (scope, self.plugin.game_epoch)}
        with patch.object(self.plugin.phBot, "set_profile", create=True, return_value=True) as native, \
             patch.object(self.plugin.phBot, "get_config_path", create=True, return_value=str(active)):
            self.assertEqual(self.plugin.available_profiles(config, live, "Camp"), ["", "Camp", "Town"])
            self.assertFalse(self.plugin.change_profile({**self.config, "gameplay_writes": False}, live, cmd))
            self.assertFalse(self.plugin.change_profile(config, live, {
                **cmd, "_local_session": (scope, self.plugin.game_epoch + 1),
            }))
            self.assertFalse(self.plugin.change_profile(config, live, {
                **cmd, "parameters": {"expected_profile": "Old", "profile": "Town"},
            }))
            self.assertFalse(self.plugin.change_profile(config, live, {
                **cmd, "parameters": {"expected_profile": "Camp", "profile": "Other"},
            }))
            native.assert_not_called()
            self.assertTrue(self.plugin.change_profile(config, live, cmd))
            native.assert_called_once_with("Town")
            self.assertTrue(self.plugin.change_profile(config, live, {
                **cmd, "parameters": {"expected_profile": "Camp", "profile": ""},
            }))
            native.assert_called_with("")

    def test_training_script_assignment_uses_verified_local_file_and_active_camp(self):
        target = {"server": "Legion", "name": "Blade"}
        config = {**self.config, "command_characters": [{**target, "settings": ["training_script"]}]}
        self.plugin.CONFIG.write_text(json.dumps(config))
        active = self.root / "Legion_Blade.Default.json"
        field = {"Enabled": True, "Path": "", "Region": 65519, "X": 129.25, "Y": -5,
                 "Radius": 35, "Pick Radius": 30}
        saved = {"Loop": {"Script": {"Field": field}}}
        active.write_text(json.dumps(saved))
        area = self.plugin.get_training_area.return_value
        area["path"] = ""
        scope = self.plugin.event_scope(config, "Legion", "Blade", 17)
        self.plugin.active_game_frame = (scope, int(time.time()))
        script = "walk,15,-8,0\nwait,300\nteleport,GATE_JINSI_06x01-bldg2,GATE_CH\nwalk,-1,20,40,0\n"

        def assignment():
            return {"parameters": {"profile": "Default", "camp": "Field", "script_id": 1,
                                   "expected_revision": self.plugin.training_script_revision(
                                       self.plugin.game_session_id(self.plugin.game_epoch), saved,
                                       self.plugin.training_script_target("Default",
                                           self.plugin.identify_training_area(area, saved)))},
                    "script": script, "_local_session": (scope, self.plugin.game_epoch),
                    "expires": int(time.time()) + 30}

        def native_assign(path):
            area["path"] = path
            return True

        me = self.plugin.get_character_data()
        with patch.object(self.plugin.phBot, "set_training_script", create=True, side_effect=native_assign) as assign, \
             patch.object(self.plugin.phBot, "get_config_path", create=True, return_value=str(active)):
            command = assignment()
            self.assertFalse(self.plugin.assign_training_script(config, me, {**command, "script": script + "custom,1\n"}))
            self.assertFalse(self.plugin.assign_training_script(config, me, {**command, "script": script + "teleport,../../x,GATE_CH\n"}))
            self.assertFalse(self.plugin.assign_training_script(config, me, {
                **command, "script": script + "teleport,İskele Görevlisi,Tayun (Doğu)\n",
            }))
            self.assertFalse(self.plugin.assign_training_script(config, me, {
                **command, "_local_session": (scope, self.plugin.game_epoch + 1),
            }))
            area["pick_radius"] += 1
            self.assertFalse(self.plugin.assign_training_script(config, me, command))
            area["pick_radius"] -= 1
            assign.assert_not_called()
            del area["name"]
            self.assertTrue(self.plugin.assign_training_script(config, me, command))
            file = Path(assign.call_args.args[0])
            self.assertEqual(file.parent, self.root / "SrosterTrainingScripts")
            self.assertEqual(file.read_text(), script)
            self.assertEqual(area["radius"], 35)
            self.assertTrue(self.plugin.assign_training_script(config, me, assignment()))
            assign.assert_called_once()
            file.write_text("changed")
            self.assertFalse(self.plugin.assign_training_script(config, me, assignment()))
            self.assertEqual(file.read_text(), "changed")

    def test_saved_training_script_handoff_updates_exact_area_and_preserves_legacy_inline_scripts(self):
        from uuid import uuid4

        target = {"server": "Legion", "name": "Blade"}
        me = self.plugin.get_character_data()
        config = {**self.config, "command_characters": [{**target, "settings": ["training_script"]}]}
        self.plugin.CONFIG.write_text(json.dumps(config))
        scope = self.plugin.event_scope(config, "Legion", "Blade", me["account_id"])
        self.plugin.active_game_frame = (scope, int(time.time()))
        self.plugin.get_profile.return_value = "Hunt"
        base = self.root / "Legion_Blade.Hunt.json"
        hold = self.root / "Legion_Blade.SrosterMasteryWrite.json"
        field = {"Enabled": True, "Path": "", "Data": ["walk,90,50,0"], "Radius": 18, "X": 90}
        hill = {"Enabled": False, "Path": "C:/private/route.txt", "Data": [], "Radius": 32, "X": 40}
        initial = {"Loop": {"Script": {"Field": field, "Hill": hill}, "Conditions": [
            {"Name": "Hill", "Type": 0, "Value": "8"},
        ]}}
        base.write_text(json.dumps(initial))
        payload = "walk,40,-8,0\nteleport,İskele Görevlisi,Tayun (Doğu)\nwait,300\n"

        def command(native, camp, script_id):
            state = self.plugin.editable_training_areas(native)
            revision = self.plugin.training_area_edit_revision(self.plugin.game_session_id(self.plugin.game_epoch), "Hunt", state)
            return {**target, "action": "assign_training_script", "id": str(uuid4()), "expires": int(time.time()) + 50,
                    "_local_session": (scope, self.plugin.game_epoch), "parameters": {
                        "profile": "Hunt", "scope": "saved", "camp": camp, "expected_revision": revision, "script_id": script_id,
                    }, **({"script": payload} if script_id is not None else {})}

        def switch(profile):
            self.plugin.get_profile.return_value = profile
            native_path.return_value = str(hold if profile == self.plugin.PROFILE_HOLD else base)
            return True

        with patch.object(self.plugin.phBot, "get_config_path", create=True, return_value=str(base)) as native_path, \
             patch.object(self.plugin.phBot, "set_profile", create=True, side_effect=switch) as toggle, \
             patch.object(self.plugin.phBot, "set_training_script", create=True) as active_assignment, \
             patch.object(self.plugin.threading, "Thread") as worker:
            with patch.object(self.plugin, "post") as post:
                report = self.plugin.collect(me)
                report["bot_controls"] = True
                self.plugin.publish(config, report, {}, protection=(str(base), base.name))
                frame = next(call.args[1] for call in post.call_args_list if len(call.args) >= 3 and call.args[2] == "training")
            self.assertEqual(frame["area_revision"], report["saved_training_script_revision"])
            self.assertTrue(report["training_named_gates"])
            self.assertNotIn("training_area_edit_revision", report)
            self.assertEqual([row["has_script"] for row in frame["areas"]], [True, True])
            self.assertNotIn("private", json.dumps(frame))
            self.assertNotIn("walk,90", json.dumps(frame))

            request = command(initial, "Hill", 1)
            self.assertIsNone(self.plugin.prepare_profile_edit(config, me, {**request, "script": "start_bot\n"}, initial))
            self.assertIsNone(self.plugin.prepare_profile_edit(config, me, {
                **request, "script": "walk,40,-8,0\nteleport,Gate\u2028extra,Tayun\n",
            }, initial))
            self.plugin.pending.put((config, target, request))
            self.plugin.handle_command()
            toggle.assert_called_once_with(self.plugin.PROFILE_HOLD)
            self.assertTrue(self.plugin.profile_writer.tick())
            self.assertFalse(self.plugin.profile_writer.tick())
            worker.assert_called_once()
            self.assertEqual(worker.call_args.kwargs["args"], (config, target, request["id"], True))
            updated = json.loads(base.read_text())
            self.assertEqual(updated["Loop"]["Script"]["Field"], field)
            self.assertEqual(updated["Loop"]["Script"]["Hill"], {**hill, "Path": "", "Data": payload.splitlines()})
            self.assertEqual(updated["Loop"]["Conditions"], initial["Loop"]["Conditions"])
            self.assertEqual(json.loads(base.with_suffix(".json.sroster.bak").read_text()), initial)
            self.assertFalse(hold.exists())
            active_assignment.assert_not_called()

            self.assertIsNone(self.plugin.prepare_profile_edit(config, me, request, updated))
            for native, camp in [(initial, "Hill"), (initial, "Field"), (updated, "Hill")]:
                clear = command(native, camp, None)
                _, cleared = self.plugin.prepare_profile_edit(config, me, clear, native)
                self.assertEqual(cleared["Loop"]["Script"][camp], {
                    **native["Loop"]["Script"][camp], "Path": "", "Data": [],
                })
                self.assertIsNone(self.plugin.prepare_profile_edit(config, me, command(cleared, camp, None), cleared))
                self.assertIsNone(self.plugin.prepare_profile_edit(config, me, {**clear, "script": payload}, native))

    def test_standard_local_script_folder_supplies_choices_without_json_settings(self):
        plugin = self.plugin
        me = plugin.get_character_data()
        folder = self.root / "SrosterScripts"
        folder.mkdir()
        source = folder / "Camp path.txt"
        source.write_text("walk,100,100,10\n")
        (folder / "Not a walk script.txt").write_text("unrecognized,100\n")
        (self.root / "Unrelated.txt").write_text("walk,100,100,10\n")
        session = ("test-session", 1)

        def choices(config, profile="Hunt"):
            return list(plugin.local_training_scripts(config, me, session, profile))

        (choice_id, label, path), = choices(self.config)
        self.assertEqual((label, path), ("Camp path", source.resolve()))
        self.assertNotEqual(choices(self.config, "Other")[0][0], choice_id)
        self.assertEqual(choices(dict(self.config, gameplay_writes=False)), [])
        self.assertEqual(choices(dict(self.config, command_characters=[self.config["characters"][0]])), [])
        source.write_text("walk,101,100,10\n")
        self.assertNotEqual(choices(self.config)[0][0], choice_id)

    def test_pc_training_script_choices_are_scoped_to_configured_files_and_current_content(self):
        target = {"server": "Legion", "name": "Blade"}
        source = self.root / "private local route.txt"
        source.write_bytes("# fixture\r\n Walk , 40, -8, 0\r\nwait,300\r\n".encode("utf-8-sig"))
        other = self.root / "other route.txt"
        other.write_text("walk,1,2,3\n")
        invalid = self.root / "invalid route.txt"
        invalid.write_text("walk,1,2,3\nstart_bot\n")
        config = {**self.config, "command_characters": [
            {**target, "settings": ["training_script"], "training_script_files": {
                "North passage": source.name, "Unsupported": invalid.name, "Gone": "missing.txt",
            }},
            {**target, "settings": [], "training_script_files": {"No permission": str(other)}},
            {**target, "name": "Other", "settings": ["training_script"], "training_script_files": {"Other": str(other)}},
        ]}
        current = {"Enabled": False, "Path": "", "Data": ["walk,90,50,0"], "Radius": 32, "X": 90}
        saved = {"Loop": {"Script": {"Hill": current}}}
        base = self.root / "Legion_Blade.Hunt.json"
        base.write_text(json.dumps(saved))
        session = self.plugin.game_session_id(self.plugin.game_epoch)
        choices = list(self.plugin.local_training_scripts(config, target, session, "Hunt"))
        self.assertEqual(len(choices), 1)
        choice_id, label, path = choices[0]
        self.assertEqual((label, path), ("North passage", source.resolve()))
        self.assertNotEqual(list(self.plugin.local_training_scripts(config, target, session, "Elsewhere"))[0][0], choice_id)
        revision = self.plugin.training_area_edit_revision(session, "Hunt", self.plugin.editable_training_areas(saved))
        command = {"action": "assign_training_script", "parameters": {"scope": "saved", "profile": "Hunt", "camp": "Hill",
                    "script_id": None, "local_script_id": choice_id, "expected_revision": revision}}

        self.plugin.get_profile.return_value = "Hunt"
        with patch.object(self.plugin, "post") as post, patch.object(self.plugin.phBot, "set_profile", create=True):
            report = self.plugin.collect(self.plugin.get_character_data())
            report["bot_controls"] = True
            self.plugin.publish(config, report, {}, protection=(str(base), base.name))
            frame = next(call.args[1] for call in post.call_args_list if len(call.args) >= 3 and call.args[2] == "training")
            self.assertEqual(frame["local_scripts"], [{"id": choice_id, "label": label}])
            self.assertEqual([entry["label"] for entry in frame["saved_area_scripts"]], ["Hill"])
            self.assertNotIn(source.name, json.dumps(frame))
            self.assertNotIn("40, -8, 0", json.dumps(frame))
            self.assertNotIn("walk,90,50,0", json.dumps(frame))

        _, updated = self.plugin.prepare_profile_edit(config, target, command, saved)
        self.assertEqual(updated["Loop"]["Script"]["Hill"], {**current, "Path": str(source.resolve()), "Data": []})
        self.assertIsNone(self.plugin.prepare_profile_edit(config, {**target, "name": "Other"}, command, saved))
        self.assertIsNone(self.plugin.prepare_profile_edit(config, target, {**command, "script": "walk,1,2,3\n"}, saved))
        source.write_text("walk,20,30,0\n")
        self.assertIsNone(self.plugin.prepare_profile_edit(config, target, command, saved))
        self.assertNotEqual(list(self.plugin.local_training_scripts(config, target, session, "Hunt"))[0][0], choice_id)

    def test_training_script_directories_discover_only_approved_native_files(self):
        plugin = self.plugin
        target = {"server": "Legion", "name": "Blade"}
        directory = self.root / "Local native walks"
        directory.mkdir()
        outside = self.root / "unapproved.txt"
        outside.write_text("walk,1,2,3\n")
        route = directory / "Salıncak.TXT"
        route.write_bytes(("walk,10,20,0\r\nteleport,İskele Görevlisi,Donwhang\r\n"
                           "wait,500\r\nwalk,-32761,30,40,0\r\n").encode("utf-16"))
        named = directory / "Already listed.txt"
        named.write_text("walk,5,6,7\n")
        (directory / "Quest only.txt").write_text("walk,10,20,0\nquest,Clerk,Fixture,safe\n")
        (directory / "Uppercase command.txt").write_text("Walk,1,2,3\n")
        (directory / ".Hidden.txt").write_text("walk,1,2,3\n")
        (directory / "Wrong suffix.md").write_text("walk,1,2,3\n")
        (directory / "Subfolder").mkdir()
        (directory / "Subfolder" / "Unapproved inside.txt").write_text("walk,1,2,3\n")
        try:
            (directory / "Linked file.txt").symlink_to(outside)
        except OSError:
            pass
        entry = {**target, "settings": ["training_script"],
                 "training_script_files": {"My pinned route": str(named)},
                 "training_script_directories": {"Hunting": directory.name, "Missing": "unavailable"}}
        config = {**self.config, "command_characters": [entry]}
        session = plugin.game_session_id(plugin.game_epoch)
        choices = list(plugin.local_training_scripts(config, target, session, "Hunt"))
        self.assertEqual([(label, path) for _, label, path in choices], [
            ("My pinned route", named.resolve()), ("Hunting / Salıncak", route.resolve()),
        ])
        self.assertFalse(list(plugin.local_training_scripts(config, {**target, "server": "Other"}, session, "Hunt")))
        self.assertFalse(list(plugin.local_quest_scripts(config, target, session, "Hunt")))
        with patch.object(plugin, "SCRIPT_DIRECTORY_ENTRIES", 2):
            self.assertEqual(list(plugin.local_training_scripts(config, target, session, "Hunt")), choices[:1])
        no_scope = {**config, "command_characters": [{**entry, "settings": []}]}
        self.assertFalse(list(plugin.local_training_scripts(no_scope, target, session, "Hunt")))

        saved = {"Loop": {"Script": {"Hill": {"Enabled": False, "Path": "", "Data": [], "Radius": 32}}}}
        choice_id = choices[1][0]
        revision = plugin.training_area_edit_revision(session, "Hunt", plugin.editable_training_areas(saved))
        command = {"action": "assign_training_script", "parameters": {"scope": "saved", "profile": "Hunt",
                   "camp": "Hill", "script_id": None, "local_script_id": choice_id, "expected_revision": revision}}
        _, updated = plugin.prepare_profile_edit(config, target, command, saved)
        self.assertEqual(updated["Loop"]["Script"]["Hill"], {
            "Enabled": False, "Path": str(route.resolve()), "Data": [], "Radius": 32,
        })
        no_directory = {**config, "command_characters": [{**entry, "training_script_directories": {}}]}
        self.assertIsNone(plugin.prepare_profile_edit(no_directory, target, command, saved))
        route.write_text("walk,12,30,0\n")
        self.assertIsNone(plugin.prepare_profile_edit(config, target, command, saved))
        route.unlink()
        self.assertIsNone(plugin.prepare_profile_edit(config, target, command, saved))

    def test_saved_training_scripts_copy_native_inline_data_or_the_current_local_reference(self):
        target = {"server": "Legion", "name": "Blade"}
        config = {**self.config, "command_characters": [{**target, "settings": ["training_script"]}]}
        source = self.root / "native private route.txt"
        source.write_text("walk,-20,30,0\nwait,400\n")
        inline = ["walk,-32761,10,20,2.5", "wait,1500", "teleport,Ferry Ticket Seller Doji,Ferry Ticket Seller Tayun"]
        destination = {"Enabled": False, "X": 12, "Radius": 45, "Polygon": [], "Path": "", "Data": []}
        definitions = {
            "Destination": destination,
            "Current area": {**destination, "Enabled": True, "Data": inline},
            "PC route": {**destination, "Path": str(source)},
            "Mixed": {**destination, "Path": str(source), "Data": inline},
            "Unsupported": {**destination, "Data": ["walk,1,2,3", "start_bot"]},
            "Unknown relative base": {**destination, "Path": source.name},
            "Unsegmented multiline script": {**destination, "Data": ["walk,1,2,3\nwait,500"]},
        }
        saved = {"Loop": {"Script": definitions, "Conditions": [{"Name": "Destination", "Type": 0, "Value": "35"}]}}
        session = self.plugin.game_session_id(self.plugin.game_epoch)

        def choices(profile="Hunt"):
            return {name: token for token, name, _, _ in self.plugin.native_training_script_choices(definitions, session, profile)}

        selected = choices()
        self.assertEqual(set(selected), {"Current area", "PC route"})
        self.assertNotEqual(selected["Current area"], choices("Other profile")["Current area"])
        native = list(self.plugin.native_training_script_choices(definitions, session, "Hunt"))
        old = self.plugin.project_saved_area_scripts(native, [], include_assignments=False)
        self.assertEqual(old, [{"id": token, "label": name} for name, token in selected.items()])
        unconfigured = self.plugin.project_saved_area_scripts(native, [], include_assignments=True)
        self.assertEqual(unconfigured, [{**old[0], "assignment": {"kind": "inline"}}, old[1]])
        configured = [dict(config["command_characters"][0], training_script_files={"Approved route": str(source)})]
        local = list(self.plugin.local_training_scripts({**config, "command_characters": configured}, target, session, "Hunt"))
        self.assertEqual(len(local), 1)
        projected = self.plugin.project_saved_area_scripts(native, local, include_assignments=True)
        self.assertEqual(projected, [unconfigured[0], {**old[1], "assignment": {"kind": "local", "id": local[0][0]}}])
        self.assertNotIn(source.name, json.dumps(projected))
        self.assertNotIn("Ferry Ticket Seller", json.dumps(projected))
        revision = self.plugin.training_area_edit_revision(session, "Hunt", self.plugin.editable_training_areas(saved))

        def assignment(token, camp="Destination"):
            return {"action": "assign_training_script", "parameters": {"profile": "Hunt", "scope": "saved",
                    "camp": camp, "expected_revision": revision, "script_id": None, "local_script_id": token}}

        result = self.plugin.prepare_profile_edit(config, target, assignment(selected["Current area"]), saved)
        _, updated = result
        self.assertEqual(updated["Loop"]["Script"], {**definitions, "Destination": {**destination, "Data": inline}})
        self.assertIsNot(updated["Loop"]["Script"]["Destination"]["Data"], inline)
        self.assertEqual(updated["Loop"]["Conditions"], saved["Loop"]["Conditions"])
        self.assertIsNone(self.plugin.prepare_profile_edit(config, target, assignment(selected["Current area"], "Current area"), saved))
        self.assertIsNone(self.plugin.prepare_profile_edit(config, {**target, "name": "Other"}, assignment(selected["PC route"]), saved))

        request = assignment(selected["PC route"])
        _, updated = self.plugin.prepare_profile_edit(config, target, request, saved)
        self.assertEqual(updated["Loop"]["Script"], {**definitions, "Destination": {**destination, "Path": str(source.resolve())}})
        source.write_text("walk,-20,50,0\n")
        self.assertIsNone(self.plugin.prepare_profile_edit(config, target, request, saved))
        self.assertNotEqual(choices()["PC route"], selected["PC route"])

    def test_lure_scripts_publish_private_choices_and_patch_only_the_saved_path(self):
        target = {"server": "Legion", "name": "Blade"}
        path = self.root / "private patrol route.txt"
        native = "walk,3,4,0\r\ncast,Howling Shout\r\nwait,300\r\nrecall\r\nuse,returnscroll\r\n"
        path.write_bytes(native.encode("utf-16"))
        unsupported = self.root / "unsupported.txt"
        unsupported.write_bytes(b"walk,3,4,0\n\x00")
        config = {**self.config, "command_characters": [
            {**target, "settings": ["lure_script"], "lure_script_files": {
                "North patrol": path.name, "Other": unsupported.name, "Missing": "missing.txt",
            }},
        ]}
        profile = {"Lure": {"AutoLureScript": "existing private path.txt", "UseLureScript": False,
                            "LureCastBuffScript": True}, "Loop": {"Script": {"Hill": {"Path": "other route.txt"}}}}
        base = self.root / "Legion_Blade.Hunt.json"
        base.write_text(json.dumps(profile))
        session = self.plugin.game_session_id(self.plugin.game_epoch)
        revision = self.plugin.lure_script_revision(session, "Hunt", profile["Lure"]["AutoLureScript"])
        [(choice_id, label, file)] = self.plugin.local_lure_scripts(config, target, session, "Hunt")
        self.assertEqual((label, file), ("North patrol", path.resolve()))
        self.assertFalse(list(self.plugin.local_training_scripts(config, target, session, "Hunt")))
        self.assertFalse(list(self.plugin.local_lure_scripts(config, {**target, "name": "Other"}, session, "Hunt")))
        self.assertNotEqual(next(self.plugin.local_lure_scripts(config, target, session, "Other"))[0], choice_id)
        request = {"action": "assign_training_script", "parameters": {"scope": "lure", "profile": "Hunt",
                   "script_id": None, "local_script_id": choice_id, "expected_revision": revision}}
        self.assertEqual(self.plugin.profile_write_spec(request), ("lure_script", "scope", "script_id"))
        self.plugin.get_profile.return_value = "Hunt"
        with patch.object(self.plugin, "post") as post, patch.object(self.plugin.phBot, "set_profile", create=True):
            report = self.plugin.collect(self.plugin.get_character_data())
            report["bot_controls"] = True
            self.plugin.publish(config, report, {}, protection=(str(base), base.name))
            frame = next(call.args[1] for call in post.call_args_list if len(call.args) >= 3 and call.args[2] == "attack")
            self.assertEqual(report["lure_script_revision"], revision)
            self.assertNotIn("local_scripts", report)
            self.assertEqual(frame["lure_script"], {"assigned": True, "revision": revision,
                             "local_scripts": [{"id": choice_id, "label": label}]})
            encoded = json.dumps([frame, report])
            self.assertNotIn(path.name, encoded)
            self.assertNotIn(profile["Lure"]["AutoLureScript"], encoded)
            self.assertNotIn("Howling Shout", encoded)
        result, updated = self.plugin.prepare_profile_edit(config, target, request, profile)
        self.assertEqual(result, str(path.resolve()))
        self.assertEqual(updated, {**profile, "Lure": {**profile["Lure"], "AutoLureScript": result}})
        self.assertIsNone(self.plugin.prepare_profile_edit(config, target, request, updated))
        self.assertIsNone(self.plugin.prepare_profile_edit(config, target, {**request, "script": native}, profile))

        clear = {**request, "parameters": {"scope": "lure", "profile": "Hunt", "script_id": None,
                 "expected_revision": self.plugin.lure_script_revision(session, "Hunt", result)}}
        cleared_path, cleared = self.plugin.prepare_profile_edit(config, target, clear, updated)
        self.assertEqual(cleared_path, "")
        self.assertEqual(cleared, {**updated, "Lure": {**updated["Lure"], "AutoLureScript": ""}})
        path.write_bytes(native.replace("wait,300", "wait,500").encode("utf-16"))
        self.assertIsNone(self.plugin.prepare_profile_edit(config, target, request, profile))

    def test_training_area_name_uses_only_matching_enabled_native_geometry(self):
        me = self.plugin.get_character_data()
        path = self.root / "Legion_Blade.Default.json"
        native = {"region": -17, "x": 129.25, "y": -5, "z": 0, "radius": 35, "pick_radius": 30,
                  "path": "C:/private/walk.txt"}
        self.plugin.get_training_area.return_value = native
        field = {"Enabled": True, "Region": 65519, "X": 129.25, "Y": -5, "Z": 0,
                 "Radius": 35, "Pick Radius": 30, "Path": "C:/private/walk.txt"}
        areas = {"Field": field, "Disabled twin": {**field, "Enabled": False},
                 "Another floor": {**field, "Z": 18}}
        saved = {"Loop": {"Script": areas}}
        path.write_text(json.dumps(saved))

        with patch.object(self.plugin.phBot, "get_config_path", create=True, return_value=str(path)) as config_path:
            report = self.plugin.collect(me)
            self.assertEqual(report["camp"], "Field")
            self.assertEqual(report["radius"], native["radius"])
            self.assertNotIn("private", json.dumps(report))
            self.assertNotIn("name", native)
            config_path.assert_called_once()

            qualified = self.plugin.identify_training_area(native, saved)
            snapshot = self.plugin.training_snapshot("Default", qualified)
            self.assertEqual(snapshot["region"], 65519)
            self.assertEqual(snapshot["camp"], "Field")

            areas["Same geometry"] = dict(field)
            path.write_text(json.dumps(saved))
            self.assertIsNone(self.plugin.collect(me)["camp"])
            self.assertIsNone(self.plugin.training_snapshot("Default", self.plugin.identify_training_area(native, saved)))
            del areas["Same geometry"]

            self.assertNotIn("name", self.plugin.identify_training_area({**native, "pick_radius": 31}, saved))
            self.assertEqual(self.plugin.identify_training_area({**native, "name": "Native name"}, saved)["name"],
                             "Native name")
            wrong_profile = self.root / "Legion_Blade.Other.json"
            wrong_profile.write_text(json.dumps(saved))
            config_path.return_value = str(wrong_profile)
            self.assertIsNone(self.plugin.collect(me)["camp"])

    def test_training_area_command_rechecks_saved_definitions_current_camp_and_game_session(self):
        from uuid import uuid4

        target = {"server": "Legion", "name": "Blade"}
        config = {**self.config, "command_characters": [{**target, "settings": ["training_area"]}]}
        self.plugin.CONFIG.write_text(json.dumps(config))
        active = self.root / "Legion_Blade.Default.json"
        field = {"Enabled": True, "Region": 65519, "X": 129.25, "Y": -5, "Radius": 35, "Pick Radius": 30}
        scripts = {"Field": field, "Next camp": {"Enabled": False, "Path": "private-script"}}
        profile = {"Loop": {"Script": scripts}, "Other": "private-setting"}
        active.write_text(json.dumps(profile))
        area = self.plugin.get_training_area.return_value
        snapshot = self.plugin.training_snapshot("Default", area)
        choices = self.plugin.training_choices(profile, snapshot)
        scope = self.plugin.event_scope(config, "Legion", "Blade", 17)
        self.plugin.active_game_frame = (scope, int(time.time()))
        claimed = (scope, self.plugin.game_epoch)
        parameters = {"expected_profile": "Default", "expected_camp": "Field",
                      "revision": choices["training_area_revision"], "area": "Next camp"}

        with patch.object(self.plugin.phBot, "set_training_area", create=True, return_value=True) as native, \
             patch.object(self.plugin.phBot, "get_config_path", create=True, return_value=str(active)), \
             patch.object(self.plugin, "send") as send, patch.object(self.plugin.threading, "Thread") as ack:
            report = self.plugin.collect(self.plugin.get_character_data())
            self.plugin.publish(config, report, {}, protection=(str(active), active.name), training=snapshot)
            sent = send.call_args.args[1]
            self.assertEqual(sent["training_area_options"], ["Field", "Next camp"])
            self.assertEqual(sent["training_area_revision"], parameters["revision"])
            self.assertNotIn("private-", json.dumps(sent))

            def dispatch(values=parameters, session=claimed):
                cmd = {**target, "id": str(uuid4()), "action": "set_training_area",
                       "expires": int(time.time()) + 30, "parameters": values, "_local_session": session}
                self.plugin.pending.put((config, target, cmd))
                self.plugin.handle_command()
                return ack.call_args.kwargs["args"][-1]

            self.assertFalse(dispatch(session=(scope, self.plugin.game_epoch + 1)))
            self.assertFalse(dispatch({**parameters, "area": "Missing"}))
            self.assertFalse(dispatch({**parameters, "expected_profile": "Previous"}))
            area["pick_radius"] += 1
            self.assertFalse(dispatch())
            area["pick_radius"] -= 1
            scripts["Next camp"]["X"] = 250
            active.write_text(json.dumps(profile))
            self.assertFalse(dispatch())
            native.assert_not_called()

            new_choices = self.plugin.training_choices(profile, snapshot)
            fresh = {**parameters, "revision": new_choices["training_area_revision"]}
            del area["name"]
            scripts["Duplicate geometry"] = dict(field)
            active.write_text(json.dumps(profile))
            ambiguous = self.plugin.training_choices(profile, snapshot)
            self.assertFalse(dispatch({**fresh, "revision": ambiguous["training_area_revision"]}))
            native.assert_not_called()
            del scripts["Duplicate geometry"]
            active.write_text(json.dumps(profile))
            self.assertTrue(dispatch(fresh))
            native.assert_called_once_with("Next camp")
            self.assertEqual(area["radius"], 35)
            self.assertEqual(area["pick_radius"], 30)

            self.plugin.get_training_area.return_value = None
            no_camp = self.plugin.training_choices(profile, self.plugin.training_snapshot("Default", None))
            self.assertTrue(dispatch({**fresh, "expected_camp": None, "revision": no_camp["training_area_revision"]}))
            self.assertEqual(native.call_count, 2)

    def test_quest_catalog_reads_game_tables_and_requires_matching_active_codes(self):
        import sqlite3
        config_dir = self.root / "Config"
        data_dir = self.root / "Data"
        config_dir.mkdir()
        data_dir.mkdir()
        catalog = data_dir / "Legion.db3"
        db = sqlite3.connect(catalog)
        try:
            db.executescript("""
                CREATE TABLE quest(id INTEGER, quest_servername TEXT, quest_name TEXT,
                    npc_start TEXT, npc_end TEXT, level INTEGER);
                CREATE TABLE monsters(id INTEGER, servername TEXT, name TEXT);
                CREATE TABLE quest_monsters(quest_servername TEXT, location TEXT);
                CREATE TABLE quest_speech(quest_servername TEXT, servername TEXT, notice TEXT);
                INSERT INTO quest VALUES(0,'Q_EVENT',NULL,'','',0),
                    (44,'Q_ART','Art Quest','NPC_START','NPC_END',12), (45,'Q_DUP','Ambiguous text','','',3);
                INSERT INTO monsters VALUES(10,'NPC_START','Guide'),(12,'MOB_WOLF','Wolf');
                INSERT INTO quest_monsters VALUES('Q_ART','MOB_WOLF,MOB_WOLF,MOB_UNKNOWN'),
                    ('Q_ART','location-area');
                INSERT INTO quest_speech VALUES('Q_ART','SN_PAYCON_Q_ART',
                    '<sml2><strong>◇ Goal</strong><br>Find &amp; bring the fragment.<br/><br/> <font color="255">◇ Reward</font><br>100 gold</sml2>'),
                    ('Q_ART','SN_CON_Q_ART_01','Progress: %d'),
                    ('Q_EVENT','SN_PAYCON_Q_ART','Wrong quest'),
                    ('Q_DUP','SN_PAYCON_Q_DUP','Duplicate one'), ('Q_DUP','SN_PAYCON_Q_DUP','Duplicate two');
            """)
        finally:
            db.close()
        config = {"quest_catalogs": {"Legion": "Legion.db3"}}
        with patch.object(self.plugin, "CONFIG", config_dir / "Sroster.json"):
            manifest, rows = self.plugin.read_quest_catalog(config, "Legion", [{"id": 44, "code": "Q_ART"}])
            self.assertRegex(manifest, r"^[a-f0-9]{64}$")
            self.assertEqual(rows[0]["id"], 0)
            self.assertEqual(rows[0]["level"], 0)
            self.assertEqual(rows[0]["name"], "Q_EVENT")
            self.assertNotIn("notice", rows[0])
            self.assertEqual(rows[1]["notice"], "◇ Goal\nFind & bring the fragment.\n\n◇ Reward\n100 gold")
            self.assertNotIn("notice", rows[2])
            self.assertEqual(rows[1]["npcs"], [{"code": "NPC_START", "name": "Guide"},
                                               {"code": "NPC_END", "name": None}])
            self.assertEqual(rows[1]["monsters"], [{"code": "MOB_WOLF", "name": "Wolf"},
                                                   {"code": "MOB_UNKNOWN", "name": None}])
            self.assertEqual(self.plugin.read_quest_catalog(config, "Legion", []), (manifest, rows))
            active_with_uncatalogued_quest = [{"id": 44, "code": "Q_ART"}, {"id": 124, "code": "Q_NEW"}]
            self.assertEqual(self.plugin.read_quest_catalog(config, "Legion", active_with_uncatalogued_quest),
                             (manifest, rows))
            self.assertIsNone(self.plugin.read_quest_catalog(config, "Legion", [{"id": 44, "code": "Q_OTHER"}]))
            self.assertIsNone(self.plugin.read_quest_catalog(config, "Legion", [{"id": 124, "code": "Q_ART"}]))
            self.assertIsNone(self.plugin.read_quest_catalog(config, "Other", []))
            self.assertIsNone(self.plugin.read_quest_catalog({"quest_catalogs": {"Legion": "../Legion.db3"}}, "Legion", []))

    def test_mastery_catalog_joins_unlearned_books_only_from_matching_local_game_data(self):
        import sqlite3
        config_dir = self.root / "Config"
        data_dir = self.root / "Data"
        config_dir.mkdir()
        data_dir.mkdir()
        connector = sqlite3.connect(data_dir / "Legion.db3")
        try:
            connector.executescript("""
                CREATE TABLE mastery(id INTEGER, type TEXT);
                CREATE TABLE skills(id INTEGER, group_id INTEGER, mastery INTEGER, skillgroup INTEGER,
                                    name TEXT, level INTEGER, servername TEXT);
                INSERT INTO mastery VALUES(3,'Force'),(4,'Weapon');
                INSERT INTO skills VALUES(99,20,3,-1,'Aura ',18,'VARIANT'),
                    (100,20,3,1,'Aura ',20,'KNOWN'),(101,20,3,1,'Aura ',24,'MORE'),
                    (201,30,3,2,'Future skill',55,'LATER'),(202,35,9,1,'Wrong class',20,'OTHER'),
                    (301,20,4,0,'Second discipline',12,'SECOND');
            """)
        finally:
            connector.close()
        with patch.object(self.plugin, "CONFIG", config_dir / "Sroster.json"):
            cfg = {"mastery_catalogs": {"Legion": "Legion.db3"}}
            native = {99: {"name": "Aura ", "mastery": 3, "level": 18, "servername": "VARIANT"},
                      100: {"name": "Aura ", "mastery": 3, "level": 20, "servername": "KNOWN"},
                      301: {"name": "Second discipline", "mastery": 4, "level": 12, "servername": "SECOND"}}
            disciplines = {3: {"name": "Fire", "level": 22}, 4: {"name": "Sword", "level": 0}}
            snapshot = self.plugin.mastery_observation(cfg, {"server": "Legion"}, disciplines, native)
            self.assertEqual(snapshot["disciplines"][0]["category"], "Force")
            self.assertEqual(snapshot["catalog"], [
                {"id": 20, "mastery": 4, "series": 0, "name": "Second discipline", "required_level": 12},
                {"id": 20, "mastery": 3, "series": 1, "name": "Aura ", "required_level": 20},
                {"id": 30, "mastery": 3, "series": 2, "name": "Future skill", "required_level": 55},
            ])
            self.assertEqual([(row["id"], row["mastery"], row["book"]) for row in snapshot["skills"]],
                             [(99, 3, 20), (100, 3, 20), (301, 4, 20)])
            native[100]["servername"] = "INCOMPATIBLE"
            self.assertIsNone(self.plugin.read_mastery_catalog(cfg, "Legion", [3], native))
            cfg["mastery_catalogs"]["Legion"] = "../Legion.db3"
            self.assertIsNone(self.plugin.read_mastery_catalog(cfg, "Legion", [3], native))

    def test_mastery_handoff_merges_only_supported_settings_into_the_flushed_profile(self):
        from uuid import uuid4
        target = {"server": "Legion", "name": "Blade"}
        me = self.plugin.get_character_data()
        config = {**self.config, "command_characters": [{**target, "settings": ["auto_mastery"]}]}
        self.plugin.CONFIG.write_text(json.dumps(config))
        scope = self.plugin.event_scope(config, "Legion", "Blade", me["account_id"])
        self.plugin.active_game_frame = (scope, int(time.time()))
        self.plugin.get_profile.return_value = ""
        base = self.root / "Legion_Blade.json"
        hold = self.root / "Legion_Blade.SrosterMasteryWrite.json"
        initial = {"Auto Mastery": {"Gap": 0, "Mastery": ["Fire"], "Skill": ["Shield"], "Other": 3},
                   "Other Settings": {"threshold": 42}}
        base.write_text(json.dumps(initial))

        def switch(profile):
            if profile == self.plugin.PROFILE_HOLD:
                flushed = json.loads(base.read_text())
                flushed["Other Settings"]["threshold"] = 50
                base.write_text(json.dumps(flushed))
            self.plugin.get_profile.return_value = profile
            native_path.return_value = str(hold if profile == self.plugin.PROFILE_HOLD else base)
            return True

        with patch.object(self.plugin.phBot, "get_config_path", create=True, return_value=str(base)) as native_path, \
             patch.object(self.plugin.phBot, "get_skills", create=True, return_value={24: {"name": "Shield"}, 25: {"name": "Aura "}}), \
             patch.object(self.plugin.phBot, "set_profile", create=True, side_effect=switch) as toggle, \
             patch.object(self.plugin.threading, "Thread") as worker:
            old = self.plugin.saved_mastery(initial)
            revision = self.plugin.mastery_revision(self.plugin.game_session_id(self.plugin.game_epoch), "", old)
            desired = {"gap": 3, "masteries": ["Fire"], "skills": ["Aura ", "Shield"]}
            command = {**target, "action": "set_auto_mastery", "id": str(uuid4()), "expires": int(time.time()) + 50,
                       "_local_session": (scope, self.plugin.game_epoch),
                       "parameters": {"profile": "", "expected_revision": revision, "settings": desired}}
            self.plugin.pending.put((config, target, command))
            self.plugin.handle_command()
            toggle.assert_called_once_with(self.plugin.PROFILE_HOLD)
            worker.assert_not_called()
            self.assertTrue(self.plugin.profile_writer.tick())
            self.assertFalse(self.plugin.profile_writer.tick())
            self.assertEqual(worker.call_args.kwargs["args"], (config, target, command["id"], True))
            self.assertEqual(worker.call_args.kwargs["kwargs"]["expected_credential"], scope[-1])
            current = json.loads(base.read_text())
            self.assertEqual(self.plugin.saved_mastery(current), desired)
            self.assertEqual(current["Auto Mastery"]["Other"], 3)
            self.assertEqual(current["Other Settings"]["threshold"], 50)
            self.assertEqual(self.plugin.saved_mastery(json.loads(base.with_suffix(".json.sroster.bak").read_text())), old)
            self.assertFalse(hold.exists())

            worker.reset_mock()
            self.plugin.profile_writer.next_restore = 0
            revision = self.plugin.mastery_revision(self.plugin.game_session_id(self.plugin.game_epoch), "", desired)
            stale = {**command, "id": str(uuid4()), "parameters": {
                "profile": "", "expected_revision": revision, "settings": {**desired, "gap": 4},
            }}
            self.plugin.pending.put((config, target, stale))
            self.plugin.handle_command()
            current = json.loads(base.read_text())
            current["Auto Mastery"]["Gap"] = 8
            base.write_text(json.dumps(current))
            self.assertTrue(self.plugin.profile_writer.tick())
            self.assertFalse(self.plugin.profile_writer.tick())
            self.assertEqual(worker.call_args.kwargs["args"], (config, target, stale["id"], False))
            self.assertEqual(json.loads(base.read_text())["Auto Mastery"]["Gap"], 8)

    def test_training_area_writes_bind_to_full_definitions_and_preserve_unedited_values(self):
        native = {"Loop": {"Script": {}, "Conditions": ["fixture"]}, "Other": 4}
        session = self.plugin.game_session_id(self.plugin.game_epoch)

        def command(profile, changes):
            revision = self.plugin.training_area_edit_revision(
                session, "Hunt", self.plugin.editable_training_areas(profile),
            )
            return {"action": "edit_training_area", "parameters": {
                "profile": "Hunt", "expected_revision": revision, "changes": changes,
            }}

        create = {"operation": "create", "name": "West", "position": {"region": 65535, "x": 4, "y": 1.5, "z": -3},
                  "radius": 30, "pick_radius": 0}
        desired, saved = self.plugin.prepare_profile_edit(self.config, {}, command(native, create), native)
        self.assertEqual(desired[0], {"West": {"Enabled": False, "Type": 0, "Data": [], "Polygon": [], "Path": "",
                                           "Region": 65535, "X": 4, "Y": 1.5, "Z": -3, "Radius": 30, "Pick Radius": 0}})
        self.assertEqual(saved["Loop"]["Conditions"], ["fixture"])
        self.assertEqual(native["Loop"]["Script"], {})
        self.assertTrue(self.plugin.saved_training_areas(saved)[0]["radius_based"])
        self.assertIsNone(self.plugin.prepare_profile_edit(self.config, {}, command(native, create), saved))
        self.assertIsNone(self.plugin.prepare_profile_edit(self.config, {}, command(saved, {**create, "name": "west"}), saved))
        west = saved["Loop"]["Script"]["West"]
        west.update(Enabled=True, Path="C:/private/route.txt", Region=-1)
        saved["Loop"]["Script"]["Polygon"] = {"Type": 1, "Enabled": False, "Polygon": [[1, 2]]}
        update = {"operation": "update", "name": "West", "pick_radius": 15,
                  "position": {"region": 65535, "x": 10, "y": 11, "z": 0}}
        desired, edited = self.plugin.prepare_profile_edit(self.config, {}, command(saved, update), saved)
        self.assertEqual(desired[0]["West"], {**west, "X": 10, "Y": 11, "Z": 0, "Pick Radius": 15})
        self.assertEqual(desired[0]["Polygon"], saved["Loop"]["Script"]["Polygon"])
        self.assertEqual(edited["Other"], 4)
        pending = command(saved, update)
        west["Path"] = "C:/private/new-route.txt"
        self.assertIsNone(self.plugin.prepare_profile_edit(self.config, {}, pending, saved))
        for invalid in (
            {"operation": "update", "name": "Polygon", "radius": 15},
            {"operation": "update", "name": "West", "enabled": False},
            {"operation": "update", "name": "West", "radius": 0},
            {"operation": "update", "name": "West", "pick_radius": -1},
        ):
            self.assertIsNone(self.plugin.prepare_profile_edit(self.config, {}, command(saved, invalid), saved))

    def test_training_area_management_keeps_native_references_consistent(self):
        west = {"Enabled": True, "Type": 0, "Polygon": [], "Path": "C:/private/training.txt"}
        east = {"Enabled": False, "Type": 1, "Polygon": [[1, 2]], "Native": 10}
        east_level = {"Name": "East", "Type": 0, "Value": "7", "Other": "retain"}
        west_level = {"Name": "West", "Type": 0, "Value": "2"}
        opaque = {"Name": "Elsewhere", "Type": 2, "Value": "unmapped"}
        native = {"Loop": {"Script": {"West": west, "East": east, "South": {"Enabled": False}},
                           "Conditions": [east_level, opaque, west_level]},
                  "Conditions": [{"Unknown action target": "south"}]}
        session = self.plugin.game_session_id(self.plugin.game_epoch)
        state = self.plugin.editable_training_areas(native)
        revision = self.plugin.training_area_edit_revision(session, "Hunt", state)

        def edit(changes, profile=native):
            command = {"action": "edit_training_area", "parameters": {
                "profile": "Hunt", "expected_revision": revision, "changes": changes,
            }}
            return self.plugin.prepare_profile_edit(self.config, {}, command, profile)

        rename = {"operation": "rename", "name": "East", "new_name": "Sunrise"}
        desired, renamed = edit(rename)
        self.assertEqual(list(renamed["Loop"]["Script"]), ["West", "Sunrise", "South"])
        self.assertEqual(renamed["Loop"]["Script"]["Sunrise"], east)
        self.assertEqual(renamed["Loop"]["Conditions"], [{**east_level, "Name": "Sunrise"}, opaque, west_level])
        self.assertEqual(renamed["Conditions"], native["Conditions"])
        self.assertEqual(self.plugin.editable_training_areas(renamed), desired)
        self.assertIsNotNone(edit({"operation": "rename", "name": "West", "new_name": "west"}))
        self.assertIsNone(edit({**rename, "new_name": "west"}))
        self.assertIsNone(edit({**rename, "name": "South"}))
        changed = {**native, "Loop": {**native["Loop"], "Conditions": [{**east_level, "Value": "8"}, opaque, west_level]}}
        self.assertIsNone(edit(rename, changed))
        external = {**native, "Quest": {"Unknown location": "East"}}
        self.assertIsNone(edit(rename, external))
        unknown_target = {**native, "Loop": {**native["Loop"], "Conditions": [{**opaque, "Name": "East"}]}}
        unknown_state = self.plugin.editable_training_areas(unknown_target)
        self.assertIsNone(self.plugin.edit_training_area(unknown_target, unknown_state, rename))

        remove = {"operation": "delete", "name": "East"}
        self.assertIsNone(edit(remove))
        self.assertIsNone(edit({**remove, "name": "West", "remove_linked_conditions": True}))
        self.assertIsNone(edit({**remove, "name": "South"}))
        desired, deleted = edit({**remove, "remove_linked_conditions": True})
        self.assertEqual(list(deleted["Loop"]["Script"]), ["West", "South"])
        self.assertEqual(deleted["Loop"]["Conditions"], [opaque, west_level])
        self.assertEqual(self.plugin.editable_training_areas(deleted), desired)
        self.assertEqual(native["Loop"]["Conditions"], [east_level, opaque, west_level])

        self.plugin.get_profile.return_value = "Hunt"
        path = self.root / "Legion_Blade.Hunt.json"
        path.write_text(json.dumps(native))
        config = {**self.config, "command_characters": [
            {"server": "Legion", "name": "Blade", "settings": ["training_area_edit"]},
        ]}
        with patch.object(self.plugin, "post") as post, patch.object(self.plugin.phBot, "set_profile", create=True):
            report = self.plugin.collect(self.plugin.get_character_data())
            report["bot_controls"] = True
            self.plugin.publish(config, report, {}, protection=(str(path), path.name))
            frame = next(call.args[1] for call in post.call_args_list if len(call.args) >= 3 and call.args[2] == "training")
            projected = {area["name"]: area["management"] for area in frame["areas"]}
            self.assertEqual(projected["East"], {"linked_conditions": 1, "unresolved_reference": False})
            self.assertEqual(projected["South"], {"linked_conditions": 0, "unresolved_reference": True})
            self.assertEqual(frame["area_revision"], report["training_area_edit_revision"])
            self.assertNotIn("private", json.dumps(frame))

        me = self.plugin.get_character_data()
        target = {"server": me["server"], "name": me["name"]}
        scope = self.plugin.event_scope(config, me["server"], me["name"], me["account_id"])
        self.plugin.active_game_frame = (scope, int(time.time()))
        area = self.plugin.get_training_area.return_value
        del area["name"]  # The saved profile has no matching live geometry.
        command = {"action": "edit_training_area", "parameters": {
            "profile": "Hunt", "expected_revision": revision,
            "changes": {**remove, "remove_linked_conditions": True},
        }, "_local_session": (scope, self.plugin.game_epoch)}
        with patch.object(self.plugin.phBot, "get_config_path", create=True, return_value=str(path)), \
             patch.object(self.plugin.phBot, "set_profile", create=True, return_value=True) as select_profile:
            self.assertFalse(self.plugin.profile_writer.start(config, target, me, command))
            select_profile.assert_not_called()
        self.assertEqual(json.loads(path.read_text()), native)

    def test_training_settings_and_saved_areas_keep_native_paths_and_conditions_local(self):
        fields_path = Path(__file__).resolve().parents[2] / "backend" / "src" / "training-fields.json"
        catalog = json.loads(fields_path.read_text())
        self.assertEqual(
            {field["key"]: (field["unit"], field.get("max")) for field in catalog},
            {f"{prefix}.{key}": rule for prefix, fields in self.plugin.TRAINING_FIELDS.items()
             for key, rule in fields.items()},
        )
        loop = {
            "Collision Detection": True, "DontWalkAround": False, "Skip Town Script": False,
            "ConditionExecuteDuringScript": False, "Navigate Drops": False, "Nav Disable Takla": True,
            "RetreatLowMP": False, "RetreatLowMPPercent": 12.5, "Monster Summon Maintain Count": 0,
            "Only Repair Equipped": True, "Conditions": [{"private": True}],
            "Script": {
                "West": {"Enabled": False, "Region": -1, "X": 15, "Y": -72, "Z": 0,
                         "Radius": 35, "Pick Radius": 12, "Path": "C:/private/route.txt", "Data": ["private"]},
                "East": {"Enabled": True, "X": 0, "Path": "", "Radius": True},
            },
        }
        native = {
            "Loop": loop, "Other": {"unmapped": 7},
            "Town": {"UseScriptWalkDelay": False, "ScriptWalkDelay": 1000, "ScriptBackCoordinate": True,
                     "ScriptBackCoordinateDelay": 15, "ReturnIfStuck": True, "ReturnIfStuckAfter": 150,
                     "Flower Slots": [{"unmapped": True}]},
            "AutoPotions": {"UseSpeedDrug": False, "OnlyUseSpeedInScript": True, "HPUsePercent": 80.5},
        }
        self.assertEqual(self.plugin.saved_training_areas(native), [
            {"name": "East", "enabled": True, "x": 0.0, "has_script": False},
            {"name": "West", "enabled": False, "region": 65535, "x": 15.0, "y": -72.0, "z": 0.0,
             "radius": 35.0, "pick_radius": 12.0, "has_script": True},
        ])
        self.assertEqual(self.plugin.saved_training_areas({"Loop": {"Script": {}}}), [])
        self.assertIsNone(self.plugin.saved_training_areas({"Loop": {"Script": []}}))
        current = self.plugin.training_fields(native)
        changes = {"loop.Collision Detection": False, "loop.DontWalkAround": True, "loop.Skip Town Script": True,
                   "loop.ConditionExecuteDuringScript": True, "loop.Navigate Drops": True,
                   "loop.RetreatLowMPPercent": 39.5, "loop.Monster Summon Maintain Count": 100,
                   "town.ScriptWalkDelay": 600000, "town.ScriptBackCoordinateDelay": 0, "town.ReturnIfStuckAfter": 3600,
                   "potions.UseSpeedDrug": True}
        session = self.plugin.game_session_id(self.plugin.game_epoch)
        revision = self.plugin.training_revision(session, "Hunt", current)
        command = {"action": "set_training", "parameters": {
            "profile": "Hunt", "expected_revision": revision, "changes": changes,
        }}
        desired, updated = self.plugin.prepare_profile_edit(self.config, {}, command, native)
        self.assertEqual(desired, {**current, **changes})
        self.assertEqual(updated["Loop"]["Script"], loop["Script"])
        self.assertEqual(updated["Loop"]["Conditions"], loop["Conditions"])
        self.assertFalse(updated["Loop"]["RetreatLowMP"])
        self.assertTrue(updated["Loop"]["Only Repair Equipped"])
        self.assertEqual(updated["Town"], {
            **native["Town"], "ScriptWalkDelay": 600000, "ScriptBackCoordinateDelay": 0, "ReturnIfStuckAfter": 3600,
        })
        self.assertEqual(updated["AutoPotions"], {**native["AutoPotions"], "UseSpeedDrug": True})
        self.assertEqual(updated["Other"], native["Other"])
        self.assertIsNone(self.plugin.edit_training(native, current, {"loop.Collision Detection": 0}))
        self.assertIsNone(self.plugin.edit_training(native, current, {"loop.Use Reverse Return Dead": True}))
        for invalid in (
            {"town.ScriptWalkDelay": 600001}, {"town.ScriptBackCoordinateDelay": 3601},
            {"town.ReturnIfStuckAfter": False}, {"loop.RetreatLowMPPercent": 100.01},
            {"loop.Monster Summon Maintain Count": 1.5}, {"potions.UseSpeedDrug": 1},
        ):
            self.assertIsNone(self.plugin.edit_training(native, current, invalid))
        self.assertIsNone(self.plugin.prepare_profile_edit(self.config, {}, command, updated))

    def test_standalone_builder_keeps_order_and_rechecks_the_current_local_file_on_enable(self):
        plugin = self.plugin
        route = self.root / "approved.txt"
        route.write_text("walk,6400,800,0\nwait,250\n", encoding="utf-8")
        denied = self.root / "unqualified.txt"
        denied.write_text("profile,Other\n", encoding="utf-8")
        character = {"server": "Legion", "name": "Blade"}
        config = dict(self.config, command_characters=[{**character, "settings": ["standalone_conditions"],
            "condition_script_files": {"Approved walk": str(route), "Unqualified": str(denied)}}])
        session = plugin.game_session_id(plugin.game_epoch)
        profile = "Hunt"
        native = {"Conditions": [], "Loop": {"Conditions": []}}
        scripts = list(plugin.local_condition_scripts(config, character, session, profile))
        self.assertEqual([entry[1] for entry in scripts], ["Approved walk"])
        token = scripts[0][0]
        clock = {"kind": "time", "clock": "23:00", "comparison": "at_or_before"}
        draft = {"predicates": [{"kind": "weekday", "day": 0}, clock, {"kind": "not_botting"}],
                 "actions": [{"kind": "script", "script_id": token}, {"kind": "disable_all"}]}

        def edit(saved, change):
            params = {"profile": profile, "expected_revision": plugin.standalone_condition_revision(session, profile, saved["Conditions"]),
                      "standalone_change": change}
            return plugin.prepare_profile_edit(config, character, {"action": "set_training", "parameters": params}, saved)

        _, saved = edit(native, {"operation": "add", "rule": draft})
        self.assertEqual(saved["Conditions"], [{"Enabled": False, "if": [
            {"if": 75, "op": 2, "value_1": "", "value_2": ""},
            {"if": 47, "op": 4, "value_1": "23:00", "value_2": ""},
            {"if": 58, "op": 2, "value_1": "", "value_2": ""},
        ], "then": [{"then": 34, "value": str(route.resolve()), "value_2": ""}, {"then": 74, "value": "", "value_2": ""}]}])
        frame = plugin.standalone_condition_frame(saved["Conditions"], "a" * 64)
        builder = plugin.standalone_condition_builder(saved["Conditions"], frame, scripts)
        self.assertEqual(builder["editable_rules"], [draft])
        self.assertNotIn(str(route), json.dumps(builder))
        self.assertIsNone(edit(saved, {"operation": "enable", "index": 0, "script_ids": []}))
        _, enabled = edit(saved, {"operation": "enable", "index": 0, "script_ids": [token]})
        self.assertTrue(enabled["Conditions"][0]["Enabled"])
        self.assertEqual(enabled["Loop"], native["Loop"])

        changed = {**draft, "actions": list(reversed(draft["actions"]))}
        replace = {"operation": "replace", "index": 0, "previous_script_ids": [token], "rule": changed}
        self.assertIsNone(edit(enabled, replace))
        _, replaced = edit(saved, replace)
        self.assertEqual([row["then"] for row in replaced["Conditions"][0]["then"]], [74, 34])
        self.assertFalse(replaced["Conditions"][0]["Enabled"])
        route.write_text("walk,6401,800,0\n", encoding="utf-8")
        self.assertIsNone(edit(saved, {"operation": "enable", "index": 0, "script_ids": [token]}))
        self.assertIsNone(edit(saved, replace))
        self.assertIsNone(edit(native, {"operation": "add", "rule": draft}))
        self.assertIsNone(edit(native, {"operation": "add", "rule": {**draft, "actions": [{"kind": "script", "path": str(route)}]}}))
        unknown = dict(saved, Conditions=[{**saved["Conditions"][0], "if": [None]}])
        self.assertIsNone(edit(unknown, {"operation": "enable", "index": 0, "script_ids": [token]}))

    def test_standalone_job_suit_predicate_round_trips_and_negotiates_older_receivers(self):
        plugin = self.plugin
        session = plugin.game_session_id(plugin.game_epoch)
        predicate = {"kind": "job_suit_not_equipped"}
        draft = {"predicates": [predicate], "actions": [{"kind": "disable_all"}]}
        native_predicate = {"if": 52, "op": 2, "value_1": "", "value_2": ""}

        def edit(saved, change):
            params = {"profile": "Hunt", "expected_revision": plugin.standalone_condition_revision(session, "Hunt", saved["Conditions"]),
                      "standalone_change": change}
            return plugin.prepare_profile_edit(self.config, {}, {"action": "set_training", "parameters": params}, saved)

        _, saved = edit({"Conditions": [], "Other": {"Keep": True}}, {"operation": "add", "rule": draft})
        self.assertFalse(saved["Conditions"][0]["Enabled"])
        self.assertEqual(saved["Conditions"][0]["if"], [native_predicate])
        self.assertEqual(saved["Other"], {"Keep": True})
        rules = saved["Conditions"]
        revision = plugin.standalone_condition_revision(session, "Hunt", rules)
        legacy = plugin.standalone_condition_frame(rules, revision)
        self.assertEqual(legacy["rules"][0]["predicates"], [{"kind": "unsupported"}])
        self.assertEqual(plugin.standalone_condition_builder(rules, legacy, []), {"scripts": [], "editable_rules": [None]})
        current = plugin.standalone_condition_frame(rules, revision, job_suit=True)
        self.assertEqual(current["rules"][0]["predicates"], [predicate])
        self.assertEqual(plugin.standalone_condition_builder(rules, current, [], job_suit=True),
                         {"scripts": [], "editable_rules": [draft], "job_suit_predicate": True})
        enable = {"operation": "enable", "index": 0, "script_ids": []}
        _, enabled = edit(saved, enable)
        self.assertTrue(enabled["Conditions"][0]["Enabled"])
        self.assertEqual(enabled["Conditions"][0]["if"], [native_predicate])

        for changed in ({"if": 51}, {"op": 1}, {"value_1": "nonempty"}, {"value_2": "nonempty"}, {"Other": True}):
            old_row = {**saved["Conditions"][0], "if": [{**native_predicate, **changed}]}
            self.assertIsNone(edit({**saved, "Conditions": [old_row]}, enable))
        self.assertIsNone(edit(saved, {"operation": "add", "rule": {**draft, "predicates": [{**predicate, "value": 1}]}}))

    def test_standalone_builder_maps_only_approved_native_function_names(self):
        plugin = self.plugin
        character = {"server": "Legion", "name": "Blade"}
        settings = {**character, "settings": ["standalone_conditions"], "condition_python_functions": {
            "Finish route": "finish_route_probe", "Raw expression": "finish_route_probe()",
            "Arguments": "finish_route_probe,0", "Duplicate route": "finish_route_probe",
        }}
        # The publisher uses the first configured label in sorted order for an approved name.
        config = dict(self.config, command_characters=[settings])
        session = plugin.game_session_id(plugin.game_epoch)
        profile = "Hunt"
        functions = list(plugin.local_condition_functions(config, character, session, profile))
        self.assertEqual([(label, name) for _, label, name in functions], [("Duplicate route", "finish_route_probe")])
        self.assertEqual(list(plugin.local_condition_functions(config, {**character, "name": "Bard"}, session, profile)), [])
        token = functions[0][0]
        self.assertNotEqual(token, next(plugin.local_condition_functions(config, character, session, "Other"))[0])
        local_python = {"kind": "local_python", "function_id": token}
        draft = {"predicates": [{"kind": "not_tracing"}], "actions": [local_python, {"kind": "disable_all"}, local_python]}

        def edit(current, operation, selected_config=config):
            revision = plugin.standalone_condition_revision(session, profile, current)
            command = {"action": "set_training", "parameters": {"profile": profile, "expected_revision": revision,
                                                                 "standalone_change": operation}}
            return plugin.prepare_profile_edit(selected_config, character, command, {"Conditions": current})

        rows, _ = edit([], {"operation": "add", "rule": draft})
        self.assertIs(rows[0]["Enabled"], False)
        raw_function = {"then": 17, "value": "finish_route_probe", "value_2": ""}
        self.assertEqual(rows[0]["then"], [raw_function, {"then": 74, "value": "", "value_2": ""}, raw_function])
        frame = plugin.standalone_condition_frame(rows, "a" * 64)
        self.assertEqual(frame["rules"][0]["actions"], ["local_python", "disable_all", "local_python"])
        self.assertEqual(plugin.standalone_condition_builder(rows, frame, [])["editable_rules"], [None])
        builder = plugin.standalone_condition_builder(rows, frame, [], functions)
        self.assertEqual(builder["editable_rules"], [draft])
        self.assertEqual(builder["functions"], [{"id": token, "label": "Duplicate route"}])
        self.assertNotIn("finish_route_probe", json.dumps(builder))

        activation = {"operation": "enable", "index": 0, "script_ids": [token, token]}
        activated, _ = edit(rows, activation)
        self.assertIs(activated[0]["Enabled"], True)
        unapproved = {**config, "command_characters": [{**settings, "condition_python_functions": {}}]}
        self.assertIsNone(edit(rows, activation, unapproved))
        self.assertIsNone(edit(rows, {**activation, "script_ids": [token]}))
        self.assertIsNone(edit([], {"operation": "add", "rule": {**draft, "actions": [
            {"kind": "local_python", "function_id": "finish_route_probe"},
        ]}}))
        self.assertIsNone(edit([], {"operation": "add", "rule": {**draft, "actions": [
            {"kind": "script", "script_id": token},
        ]}}))

    def test_item_count_predicates_round_trip_the_reviewed_name_and_threshold(self):
        plugin = self.plugin
        predicate = {"kind": "item_count", "item": "  İtem of Light", "count": 0}
        base = {"predicates": [predicate], "actions": [{"kind": "disable_all"}]}
        native = {"if": 21, "op": 0, "value_1": predicate["item"], "value_2": "0"}
        rule = plugin.native_standalone_draft(base, {}, {})
        self.assertEqual(rule, {"Enabled": False, "if": [native], "then": [
            {"then": 74, "value": "", "value_2": ""},
        ]})
        self.assertEqual(plugin.standalone_predicate(native), predicate)
        frame = plugin.standalone_condition_frame([rule], "a" * 64)
        self.assertEqual(plugin.standalone_condition_builder([rule], frame, [])["editable_rules"], [None])
        for suggestions in (None, [], [predicate["item"]]):
            options = {"suggestions": suggestions}
            current = plugin.standalone_condition_builder([rule], frame, [], item_count=options)
            self.assertEqual(current["item_count"], options)
            self.assertEqual(current["editable_rules"], [base])

        self.assertIsNone(plugin.condition_item_suggestions({}, {}))
        self.assertEqual(plugin.condition_item_suggestions({"inventory": []}, {}), [])
        carried = {"inventory": [{"name": "İtem of Light"}, {"name": "Crest"}],
                   "avatar": {"items": [{"name": "Coat"}]}}
        other = {"equipment": {"items": [{"name": "Crest"}]},
                 "storage": {"items": [{"name": "Stored"}]}}
        self.assertEqual(plugin.condition_item_suggestions(carried, other), ["Coat", "Crest", "İtem of Light"])
        self.assertEqual(plugin.native_standalone_predicate({**predicate, "count": 2**32 - 1}, item_count=True)["value_2"], "4294967295")
        for invalid in ({"count": -1}, {"count": 1.5}, {"count": True}, {"count": 2**32},
                        {"item": ""}, {"item": "Name\nsecond line"}, {"comparison": "less_than"}):
            self.assertIsNone(plugin.native_standalone_predicate({**predicate, **invalid}, item_count=True))
        for unqualified in ({"op": 5}, {"value_2": "00"}, {"NewField": True}):
            changed = {**rule, "if": [{**native, **unqualified}]}
            self.assertIsNone(plugin.editable_standalone_rule(changed, {}, {}, item_count=True))

        session = plugin.game_session_id(plugin.game_epoch)
        saved = {"Conditions": [], "Loop": {"Conditions": []}}

        def prepare(profile, change):
            revision = plugin.standalone_condition_revision(session, "Hunt", profile["Conditions"])
            command = {"parameters": {"profile": "Hunt", "expected_revision": revision,
                                       "standalone_change": change}}
            return plugin.prepare_standalone_condition(self.config, {}, command, profile, session)

        _, updated = prepare(saved, {"operation": "add", "rule": base})
        self.assertEqual(updated, {**saved, "Conditions": [rule]})
        _, enabled = prepare(updated, {"operation": "enable", "index": 0, "script_ids": []})
        self.assertEqual(enabled["Conditions"], [{**rule, "Enabled": True}])

    def test_standalone_conditions_hide_local_values_and_save_only_the_reviewed_row(self):
        plugin = self.plugin
        inputs = {
            "Enabled": True,
            "if": [{"if": 76, "op": 2, "value_1": "", "value_2": ""},
                   {"if": 47, "op": 4, "value_1": "20:45", "value_2": ""},
                   {"if": 21, "op": 0, "value_1": "Jewel Box", "value_2": "10"},
                   {"if": 52, "op": 2, "value_1": "private-native-argument", "value_2": ""}],
            "then": [{"then": 17, "value": "private_function", "value_2": ""},
                     {"then": 34, "value": "C:/private/path.txt", "value_2": ""},
                     {"then": 74, "value": "", "value_2": ""}],
            "Unknown": {"field": "retained"},
        }
        native = {"Conditions": [inputs, {"Enabled": False, "if": [], "then": []}, None],
                  "Loop": {"Conditions": [{"Type": 0, "Name": "Hills", "Value": "11"}]}}
        session = plugin.game_session_id(plugin.game_epoch)
        revision = plugin.standalone_condition_revision(session, "Hunt", native["Conditions"])
        frame = plugin.standalone_condition_frame(native["Conditions"], revision)
        self.assertEqual(frame["rules"][0], {"enabled": True, "predicates": [
            {"kind": "weekday", "day": 1}, {"kind": "time", "clock": "20:45", "comparison": "at_or_before"},
            {"kind": "item_count", "item": "Jewel Box", "count": 10}, {"kind": "unsupported"},
        ], "actions": ["local_python", "script", "disable_all"]})
        self.assertIsNone(frame["rules"][2]["enabled"])
        self.assertNotIn("private", json.dumps(frame))
        self.assertEqual(plugin.standalone_condition_frame([], None), {"revision": None, "rules": []})
        self.assertIsNone(plugin.standalone_condition_state({"Loop": native["Loop"]}))

        def prepare(operation, index, saved=native, expected=revision):
            cmd = {"action": "set_training", "parameters": {"profile": "Hunt", "expected_revision": expected,
                    "standalone_change": {"operation": operation, "index": index}}}
            self.assertEqual(plugin.profile_write_spec(cmd), ("standalone_conditions", "standalone_change"))
            return plugin.prepare_profile_edit(self.config, {}, cmd, saved)

        desired, disabled = prepare("disable", 0)
        self.assertEqual(desired[0], {**inputs, "Enabled": False})
        self.assertEqual(disabled["Loop"], native["Loop"])
        self.assertEqual(native["Conditions"][0]["Enabled"], True)
        self.assertIsNone(prepare("remove", 0, disabled))
        disabled_revision = plugin.standalone_condition_revision(session, "Hunt", desired)
        post_remove, removed = prepare("remove", 0, disabled, disabled_revision)
        self.assertEqual(post_remove, native["Conditions"][1:])
        self.assertEqual(removed["Loop"], native["Loop"])
        for operation, index in (("enable", 0), ("disable", 1), ("remove", 2), ("remove", True)):
            self.assertIsNone(prepare(operation, index))

    def test_training_condition_edits_preserve_native_order_and_unsupported_rows(self):
        unknown = {"Name": "West", "Type": 2, "Value": "private-fixture"}
        native = {"Conditions": [{"private": "standalone-fixture"}], "Loop": {
            "Script": {"West": {"Enabled": True}, "East": {"Enabled": False}},
            "Conditions": [{"Name": "West", "Type": 0, "Value": "7", "Other": "retain"}, unknown],
        }}
        state = self.plugin.training_condition_state(native)
        self.assertEqual(self.plugin.project_training_conditions(state), [
            {"kind": "level", "area": "West", "level": 7}, {"kind": "unsupported"},
        ])
        session = self.plugin.game_session_id(self.plugin.game_epoch)
        revision = self.plugin.training_condition_revision(session, "Hunt", state)

        def edit(changes, profile=native, expected=revision):
            command = {"action": "edit_training_condition", "parameters": {
                "profile": "Hunt", "expected_revision": expected, "changes": changes,
            }}
            return self.plugin.prepare_profile_edit(self.config, {}, command, profile)

        add = {"operation": "add", "area": "East", "level": 20}
        desired, saved = edit(add)
        self.assertEqual(desired[1], [*native["Loop"]["Conditions"], {"Name": "East", "Type": 0, "Value": "20"}])
        self.assertEqual(self.plugin.training_condition_state(saved), desired)
        self.assertEqual(saved["Conditions"], native["Conditions"])
        self.assertIsNone(edit(add, saved))
        self.assertIsNone(edit(add, {**native, "Loop": {**native["Loop"], "Conditions": [
            native["Loop"]["Conditions"][0], {**unknown, "Value": "changed-locally"},
        ]}}))

        _, replaced = edit({"operation": "replace", "index": 0, "area": "East", "level": 255})
        self.assertEqual(replaced["Loop"]["Conditions"], [
            {"Name": "East", "Type": 0, "Value": "255", "Other": "retain"}, unknown,
        ])
        _, removed = edit({"operation": "remove", "index": 0})
        self.assertEqual(removed["Loop"]["Conditions"], [unknown])
        for invalid in ({"operation": "clear"}, {"operation": "remove", "index": 1},
                        {"operation": "remove", "index": True}, {"operation": "add", "area": "Missing", "level": 20},
                        {"operation": "add", "area": "West", "level": 7}):
            self.assertIsNone(edit(invalid))

        clean = {**native, "Loop": {**native["Loop"], "Conditions": desired[1][-1:]}}
        clean_revision = self.plugin.training_condition_revision(session, "Hunt", self.plugin.training_condition_state(clean))
        _, cleared = edit({"operation": "clear"}, clean, clean_revision)
        self.assertEqual(cleared["Loop"]["Conditions"], [])

        self.plugin.get_profile.return_value = "Hunt"
        path = self.root / "Legion_Blade.Hunt.json"
        path.write_text(json.dumps(native))
        config = {**self.config, "command_characters": [
            {"server": "Legion", "name": "Blade", "settings": ["training_conditions"]},
        ]}
        with patch.object(self.plugin, "post") as post, patch.object(self.plugin.phBot, "set_profile", create=True):
            report = self.plugin.collect(self.plugin.get_character_data())
            report["bot_controls"] = True
            self.plugin.publish(config, report, {}, protection=(str(path), path.name))
            frame = next(call.args[1] for call in post.call_args_list if len(call.args) >= 3 and call.args[2] == "training")
            self.assertEqual(frame["conditions"], self.plugin.project_training_conditions(state))
            self.assertEqual(frame["condition_revision"], report["training_conditions_edit_revision"])
            self.assertNotIn("private-fixture", json.dumps(frame))
            self.assertNotIn("standalone-fixture", json.dumps(frame))

    def test_training_flowers_preserve_unedited_native_slots_and_hide_unknown_items(self):
        empty = {"Enabled": False, "Item": "", "Region": 0, "X": 0, "Y": 0}
        cave = {**empty, "Item": "private-fixture-item", "Region": -1, "X": 3, "Y": 9, "Other": "keep"}
        unsupported = {"Enabled": 1, "Other": "private-slot-fixture"}
        native = {"Town": {"SummonFlower": False, "Flower Slots": [cave, dict(empty), unsupported,
                  {**empty, "Region": 1, "X": 4, "Y": 10}, dict(empty)], "UseSpeedDrug": False}}
        state = self.plugin.training_flower_state(native)
        projection = self.plugin.project_training_flowers(state)
        self.assertEqual(projection["slots"][:3], [
            {"enabled": False, "item": None, "position": {"region": 65535, "x": 3, "y": 9}},
            {"enabled": False, "item": "", "position": None}, None,
        ])
        self.assertNotIn("private", json.dumps(projection))
        session = self.plugin.game_session_id(self.plugin.game_epoch)
        revision = self.plugin.training_flower_revision(session, "Hunt", state)

        def edit(changes, profile=native):
            command = {"action": "edit_training_flowers", "parameters": {
                "profile": "Hunt", "expected_revision": revision, "changes": changes,
            }}
            return self.plugin.prepare_profile_edit(self.config, {}, command, profile)

        changes = {"enabled": True, "slots": [
            {"slot": 1, "spot": {"kind": "set", "region": 65535, "x": 8, "y": -1}},
            {"slot": 2, "enabled": True, "item": "ITEM_ETC_SUMMON_FLOWER_05"},
            {"slot": 4, "spot": {"kind": "clear"}},
        ]}
        desired, saved = edit(changes)
        self.assertEqual(saved["Town"], {**native["Town"], "SummonFlower": True, "Flower Slots": [
            {**cave, "X": 8, "Y": -1}, {**empty, "Enabled": True, "Item": "ITEM_ETC_SUMMON_FLOWER_05"},
            unsupported, empty, empty,
        ]})
        self.assertEqual(self.plugin.training_flower_state(saved), desired)
        self.assertEqual(native["Town"]["Flower Slots"][0], cave)
        self.assertIsNone(edit(changes, saved))
        for changes in (
            {"enabled": False}, {"enabled": 1}, {"slots": [{"slot": 3, "enabled": True}]},
            {"slots": [{"slot": 2, "item": "unknown"}]},
            {"slots": [{"slot": 2, "enabled": True}, {"slot": 2, "item": ""}]},
            {"slots": [{"slot": 2, "spot": {"kind": "set", "region": 1, "x": 0, "y": 1000001}}]},
        ):
            self.assertIsNone(edit(changes))
        master_only = {"Town": {"SummonFlower": False}}
        self.assertEqual(self.plugin.edit_training_flowers(master_only, (False, None), {"enabled": True}),
                         ((True, None), {"Town": {"SummonFlower": True}}))

        self.plugin.get_profile.return_value = "Hunt"
        path = self.root / "Legion_Blade.Hunt.json"
        path.write_text(json.dumps(native))
        config = {**self.config, "command_characters": [
            {"server": "Legion", "name": "Blade", "settings": ["training_flowers"]},
        ]}
        first = "ITEM_ETC_SUMMON_FLOWER_01"
        last = "ITEM_ETC_SUMMON_FLOWER_05"
        native_items = {
            first: {"servername": "OTHER_ITEM", "name": "Mismatched name"},
            last: {"servername": last, "name": " Flor de neve "},
        }
        with patch.object(self.plugin, "post") as post, patch.object(self.plugin.phBot, "set_profile", create=True), \
                patch.object(self.plugin.phBot, "get_item_string", side_effect=native_items.get, create=True):
            self.assertIsNone(edit({"slots": [{"slot": 2, "item": first}]}))
            self.assertIsNotNone(edit({"slots": [{"slot": 2, "item": last}]}))
            choices = self.plugin.training_flower_choices()
            self.assertEqual(choices, [{"value": last, "label": "Flor de neve"}])
            report = self.plugin.collect(self.plugin.get_character_data())
            report["bot_controls"] = True
            self.plugin.publish(config, report, {}, protection=(str(path), path.name), flower_choices=choices)
            frame = next(call.args[1] for call in post.call_args_list if len(call.args) >= 3 and call.args[2] == "training")
            self.assertEqual(frame["flowers"], projection)
            self.assertEqual(frame["flower_choices"], choices)
            self.assertEqual(frame["flower_revision"], report["training_flowers_edit_revision"])
            self.assertNotIn("private", json.dumps(frame))
            del native_items[last]
            self.assertEqual(self.plugin.training_flower_choices(), [])
            self.assertIsNone(edit({"slots": [{"slot": 2, "item": last}]}))

    def test_quest_options_publish_and_preserve_other_loop_settings(self):
        fields_path = Path(__file__).resolve().parents[2] / "backend" / "src" / "quest-option-fields.json"
        catalog = json.loads(fields_path.read_text())
        self.assertEqual(
            {field["key"]: (field["unit"], field.get("max")) for field in catalog},
            {f"{prefix}.{key}": rule for prefix, fields in self.plugin.QUEST_OPTION_FIELDS.items()
             for key, rule in fields.items()},
        )
        native = {"Loop": {"Higher Quests": True, "Higher Quests Level": 5, "QuestChangeTraining": False,
                           "Quest Training Area": {"fixture-quest": "local-fixture"}, "EnableTC": True}}
        self.plugin.get_profile.return_value = "Hunt"
        path = self.root / "Legion_Blade.Hunt.json"
        path.write_text(json.dumps(native))
        config = {**self.config, "command_characters": [
            {"server": "Legion", "name": "Blade", "settings": ["quest_options"]},
        ]}
        with patch.object(self.plugin, "post") as post, patch.object(self.plugin.phBot, "set_profile", create=True):
            report = self.plugin.collect(self.plugin.get_character_data())
            report["bot_controls"] = True
            self.plugin.publish(config, report, {}, protection=(str(path), path.name))
            frame = next(call.args[1] for call in post.call_args_list
                         if len(call.args) >= 3 and call.args[2] == "quest_options")
        observed = self.plugin.quest_option_fields(native)
        self.assertEqual(frame["values"], observed)
        self.assertEqual(frame["revision"], report["quest_options_edit_revision"])
        self.assertEqual(report["quest_options_edit_keys"], sorted(observed))
        self.assertNotIn("local-fixture", json.dumps(frame))

        changes = {"loop.Higher Quests": False, "loop.Higher Quests Level": 255, "loop.QuestChangeTraining": True}
        command = {"action": "set_quest_options", "parameters": {
            "profile": "Hunt", "expected_revision": frame["revision"], "changes": changes,
        }}
        desired, updated = self.plugin.prepare_profile_edit(config, {}, command, native)
        self.assertEqual(desired, {**observed, **changes})
        self.assertEqual(updated, {"Loop": {**native["Loop"], "Higher Quests": False,
                                           "Higher Quests Level": 255, "QuestChangeTraining": True}})
        self.assertIsNone(self.plugin.prepare_profile_edit(config, {}, command, updated))
        for invalid in ({"loop.Higher Quests Level": 256}, {"loop.Higher Quests Level": False},
                        {"loop.Danger": True}, {"loop.Quest Training Area": {}}):
            self.assertIsNone(self.plugin.edit_quest_options(native, observed, invalid))
        self.assertEqual(self.plugin.quest_option_fields({"Loop": {"Higher Quests": False, "Higher Quests Level": 0}}),
                         {"loop.Higher Quests": False, "loop.Higher Quests Level": 0})

    def test_trade_loop_order_preserves_opaque_rows_and_other_options(self):
        plugin = self.plugin
        session = plugin.game_session_id(plugin.game_epoch)
        runs = [{"Unknown": ["first", "C:/native/private.txt"]}, ["second", False], {"Unmapped": 7}]
        native = {"Trade": {"Loop": runs, "Repeat Trade Loop Count": 5}, "Other": {"preserve": True}}
        expected = plugin.trade_loop_snapshot(native, "Hunt", session)["revision"]

        def change(order, *, source=native, trading=False):
            request = {"action": "set_trade_options", "parameters": {
                "profile": "Hunt", "expected_revision": expected, "loop_order": order}}
            self.assertEqual(plugin.profile_write_spec(request), ("trade_options", "loop_order"))
            return plugin.prepare_profile_edit(self.config, {"trading": trading}, request, source)

        revision, updated = change([2, 0])
        self.assertEqual(updated, {**native, "Trade": {**native["Trade"], "Loop": [runs[2], runs[0]]}})
        self.assertEqual(revision, plugin.trade_loop_snapshot(updated, "Hunt", session)["revision"])
        self.assertEqual(len(native["Trade"]["Loop"]), 3)
        self.assertEqual(change([])[1]["Trade"]["Loop"], [])
        for invalid in ([True], [-1], [3], [0, 0], [0, 1, 2], {"run": 0}):
            self.assertIsNone(change(invalid))
        self.assertIsNone(change([2, 0], trading=True))
        self.assertIsNone(change([2, 0], trading=None))
        self.assertIsNone(change([2, 0], source={**native, "Trade": {"Loop": list(reversed(runs))}}))

    def test_trade_options_publish_and_edit_one_transport_mode_without_touching_the_route(self):
        fields_path = Path(__file__).resolve().parents[2] / "backend" / "src" / "trade-option-fields.json"
        catalog = json.loads(fields_path.read_text())
        mode_key = self.plugin.TRADE_TRANSPORT_MODE
        self.assertEqual({field["key"]: (field["unit"], field.get("max")) for field in catalog if field["key"] != mode_key},
                         {f"trade.{key}": rule for key, rule in self.plugin.TRADE_OPTION_FIELDS["trade"].items()})
        self.assertEqual([choice["value"] for choice in catalog[-1]["choices"]], list(self.plugin.TRADE_TRANSPORT_FLAGS))
        native = {"Trade": {"Repeat Trade Loop": False, "Repeat Trade Loop Count": 0, "Attack Thieves": False,
                            "Attack Radius": 25, "Use Return Scroll": False, "Skip Town Loop": False,
                            "Stay On Transport": True, "Stay Off Transport": False, "Remount": False,
                            "Loop": [{"local_only": "private-fixture"}]}, "Other": {"preserve": True}}
        self.plugin.get_profile.return_value = "Hunt"
        path = self.root / "Legion_Blade.Hunt.json"
        path.write_text(json.dumps(native))
        config = {**self.config, "command_characters": [
            {"server": "Legion", "name": "Blade", "settings": ["trade_options"]},
        ]}
        with patch.object(self.plugin, "post") as post, patch.object(self.plugin.phBot, "set_profile", create=True):
            report = self.plugin.collect(self.plugin.get_character_data())
            report["bot_controls"] = True
            self.plugin.publish(config, report, {}, protection=(str(path), path.name))
            frame = next(call.args[1] for call in post.call_args_list if len(call.args) >= 3 and call.args[2] == "trade_options")
        observed = self.plugin.trade_option_fields(native)
        self.assertEqual(frame["values"], observed)
        self.assertEqual(observed[mode_key], "stay_on")
        self.assertEqual(report["trade_options_edit_keys"], sorted(observed))
        self.assertEqual(frame["revision"], report["trade_options_edit_revision"])
        self.assertNotIn("private-fixture", json.dumps(frame))
        self.assertEqual(report["trade_loop"], self.plugin.trade_loop_snapshot(native, "Hunt", report["game_session"]))
        self.assertEqual(report["trade_loop"]["runs"], 1)
        self.assertTrue(report["trade_loop_edit"])
        self.assertNotIn("private-fixture", json.dumps(report))
        for mode, flag in self.plugin.TRADE_TRANSPORT_FLAGS.items():
            changes = {mode_key: mode, "trade.Attack Radius": 0, "trade.Repeat Trade Loop Count": 10000}
            command = {"action": "set_trade_options", "parameters": {
                "profile": "Hunt", "expected_revision": frame["revision"], "changes": changes,
            }}
            desired, updated = self.plugin.prepare_profile_edit(config, {}, command, native)
            self.assertEqual(desired, {**observed, **changes})
            self.assertTrue(updated["Trade"][flag])
            self.assertEqual(sum(updated["Trade"][key] for key in self.plugin.TRADE_TRANSPORT_FLAGS.values()), 1)
            self.assertFalse(updated["Trade"]["Repeat Trade Loop"])
            self.assertEqual(updated["Trade"]["Loop"], native["Trade"]["Loop"])
            self.assertEqual(updated["Other"], native["Other"])
            self.assertIsNone(self.plugin.prepare_profile_edit(config, {}, command, updated))
        conflict = {"Trade": {**native["Trade"], "Remount": True}}
        self.assertNotIn(mode_key, self.plugin.trade_option_fields(conflict))
        self.assertIsNone(self.plugin.edit_trade_options(conflict, self.plugin.trade_option_fields(conflict), {mode_key: "stay_off"}))
        for invalid in ({mode_key: "unknown"}, {mode_key: ["stay_on"]}, {"trade.Attack Radius": 1001},
                        {"trade.Repeat Trade Loop Count": False}, {"trade.Loop": []}):
            self.assertIsNone(self.plugin.edit_trade_options(native, observed, invalid))

    def test_attack_lure_uses_exact_learned_skill_names_and_preserves_the_script_path(self):
        native = {"Skills": {"HealAllPartyMP": 0, "CastDevilSpirit": False},
                  "Auto Resurrect": {"Resurrect Limit": False, "Resurrect Limit Count": 0},
                  "Lure": {"CastSkill": False, "CastSkillName": "Old skill", "AutoLureScript": "local-fixture",
                           "UseLureScript": False, "LureWalkDelayEdge": 5000, "LureCastBuffScript": False}}
        observed = self.plugin.attack_fields(native)
        self.assertEqual(observed["lure.CastSkillName"], "Old skill")
        self.assertNotIn("local-fixture", json.dumps(observed))
        self.assertIsNone(self.plugin.attack_fields({"Lure": {"CastSkillName": 123}}))
        self.assertEqual(self.plugin.attack_fields({"Lure": {"CastSkillName": ""}}), {"lure.CastSkillName": ""})
        updates = {"lure.CastSkill": True, "lure.CastSkillName": "Native skill ", "lure.UseLureScript": True,
                   "lure.LureWalkDelayEdge": 0, "skills.HealAllPartyMP": 100, "revive.Resurrect Limit Count": 7}
        skills = {1: {"name": "Basic action", "mastery": 0}, 22: {"name": "Native skill ", "mastery": 257, "can_cast": False}}
        with patch.object(self.plugin.phBot, "get_skills", create=True, return_value=skills) as read:
            expected, edited = self.plugin.edit_attack(native, observed, updates)
            self.assertEqual(expected, {**observed, **updates})
            self.assertEqual(edited["Lure"]["CastSkillName"], "Native skill ")
            self.assertTrue(edited["Lure"]["UseLureScript"])
            self.assertEqual(edited["Lure"]["AutoLureScript"], "local-fixture")
            self.assertFalse(edited["Auto Resurrect"]["Resurrect Limit"])
            self.assertFalse(edited["Skills"]["CastDevilSpirit"])
            for name in ("Native skill", "Basic action", "Unknown"):
                self.assertIsNone(self.plugin.edit_attack(native, observed, {"lure.CastSkillName": name}))
            self.assertIsNone(self.plugin.edit_attack(native, observed, {"lure.LureWalkDelayEdge": 600001}))
            self.assertIsNone(self.plugin.edit_attack(native, observed, {"revive.Resurrect Limit Count": 1001}))
            read.return_value = None
            self.assertIsNone(self.plugin.edit_attack(native, observed, updates))
            self.assertEqual(self.plugin.edit_attack(native, observed, {"lure.CastSkillName": ""})[0]["lure.CastSkillName"], "")

    def test_guild_invitation_settings_publish_and_patch_the_observed_profile(self):
        native = {"Guild": {"Invite All": False, "Invite All Level": 0, "Accept All": False,
                            "Decline All": True, "Another setting": "keep"},
                  "Academy": {"Invite": False}}
        self.plugin.get_profile.return_value = "Hunt"
        path = self.root / "Legion_Blade.Hunt.json"
        path.write_text(json.dumps(native))
        config = {**self.config, "command_characters": [
            {"server": "Legion", "name": "Blade", "settings": ["guild"]},
        ]}
        with patch.object(self.plugin, "post") as post, patch.object(self.plugin.phBot, "set_profile", create=True):
            report = self.plugin.collect(self.plugin.get_character_data())
            report["bot_controls"] = True
            self.plugin.publish(config, report, {}, protection=(str(path), path.name))
            frame = next(call.args[1] for call in post.call_args_list
                         if len(call.args) >= 3 and call.args[2] == "guild")
        values = frame["values"]
        raw = (Path(__file__).resolve().parents[2] / "backend" / "src" / "guild-fields.json").read_text()
        self.assertEqual({field["key"]: (field["unit"], field.get("max")) for field in json.loads(raw)},
                         {f"guild.{key}": rule for key, rule in self.plugin.GUILD_FIELDS["guild"].items()})
        self.assertEqual(values, {"guild.Invite All": False, "guild.Invite All Level": 0,
                                  "guild.Accept All": False, "guild.Decline All": True})
        self.assertEqual(report["guild_edit_keys"], sorted(values))
        self.assertEqual(frame["revision"], report["guild_edit_revision"])
        changes = {"guild.Invite All": True, "guild.Invite All Level": 120, "guild.Accept All": True}
        command = {"action": "set_guild", "parameters": {
            "profile": "Hunt", "expected_revision": frame["revision"], "changes": changes,
        }}
        desired, updated = self.plugin.prepare_profile_edit(config, {}, command, native)
        self.assertEqual(desired, {**values, **changes})
        self.assertEqual(updated["Guild"], {**native["Guild"], "Invite All": True,
                                           "Invite All Level": 120, "Accept All": True})
        self.assertEqual(updated["Academy"], native["Academy"])
        self.assertIsNone(self.plugin.prepare_profile_edit(config, {}, command, updated))
        for invalid in (-1, 2**31, True, 2.5):
            self.assertIsNone(self.plugin.edit_guild(native, values, {"guild.Invite All Level": invalid}))
        missing = {"Guild": {"Invite All": 0, "Decline All": False}}
        self.assertEqual(self.plugin.guild_fields(missing), {"guild.Decline All": False})

    def test_academy_preserves_native_choices_and_keeps_the_password_and_list_local(self):
        native = {"Academy": {
            "Accept All Invites": True, "Accept From List": False, "Invite All": True, "Invite From List": False,
            "Accept": False, "Invite": False, "Academy Refuse Invites": False, "Auto Graduate": False,
            "Auto Graduate Level": 40, "Matching Require Password": False, "Matching Password": "local-fixture",
            "Accept/Invite List": ["^ExampleMember$"], "Apprentice": True, "Assistant": False,
            "Auto Form Matching": False, "Matching Title": "", "Join By Name": False, "Matching Player Name": "",
            "Join By Title": False, "Matching Join Title": "", "Future Rule": {"legacy": True},
        }, "Party": {"Leave": True}}
        self.plugin.get_profile.return_value = "Hunt"
        path = self.root / "Legion_Blade.Hunt.json"
        path.write_text(json.dumps(native))
        config = {**self.config, "command_characters": [
            {"server": "Legion", "name": "Blade", "settings": ["academy"]},
        ]}
        with patch.object(self.plugin, "post") as post, patch.object(self.plugin.phBot, "set_profile", create=True):
            report = self.plugin.collect(self.plugin.get_character_data())
            report["bot_controls"] = True
            self.plugin.publish(config, report, {}, protection=(str(path), path.name))
            frame = next(call.args[1] for call in post.call_args_list
                         if len(call.args) >= 3 and call.args[2] == "academy")
        observed = frame["values"]
        catalog = Path(__file__).resolve().parents[2] / "backend" / "src" / "academy-fields.json"
        self.assertEqual(set(observed), {field["key"] for field in json.loads(catalog.read_text())})
        self.assertEqual(report["academy_edit_keys"], sorted(observed))
        self.assertEqual(frame["revision"], report["academy_edit_revision"])
        self.assertEqual(report["academy_password_revision"], self.plugin.matching_password_revision(
            report["game_session"], "Hunt", "academy", native))
        self.assertEqual(observed["academy.accept_mode"], "all")
        self.assertEqual(observed["academy.invite_mode"], "all")
        self.assertEqual(observed["academy.matching_role"], "apprentice")
        self.assertEqual(observed["academy.password_status"], "configured")
        self.assertEqual(observed["academy.list_status"], "native")
        self.assertNotIn("local-fixture", json.dumps([report, frame]))
        self.assertNotIn("ExampleMember", json.dumps(frame))

        changes = {"academy.accept_mode": "listed", "academy.invite_mode": "listed",
                   "academy.matching_role": "assistant", "academy.Matching Require Password": True,
                   "academy.Auto Graduate Level": 255, "academy.Join By Title": True,
                   "academy.Matching Join Title": "Night academy"}
        command = {"action": "set_academy", "parameters": {
            "profile": "Hunt", "expected_revision": frame["revision"], "changes": changes,
        }}
        desired, updated = self.plugin.prepare_profile_edit(config, {}, command, native)
        self.assertEqual(desired, {**observed, **changes})
        academy = updated["Academy"]
        self.assertEqual((academy["Accept All Invites"], academy["Accept From List"]), (False, True))
        self.assertEqual((academy["Invite All"], academy["Invite From List"]), (False, True))
        self.assertEqual((academy["Apprentice"], academy["Assistant"]), (False, True))
        for key in ("Future Rule", "Matching Password", "Accept/Invite List", "Accept", "Invite", "Matching Title"):
            self.assertEqual(academy[key], native["Academy"][key])
        self.assertEqual(updated["Party"], native["Party"])
        for invalid in ({"academy.matching_role": "unset"}, {"academy.list_status": "empty"},
                        {"academy.Auto Graduate Level": 0}, {"academy.Join By Name": True}):
            self.assertIsNone(self.plugin.edit_academy(native, observed, invalid))
        self.assertIsNone(self.plugin.edit_academy(updated, desired, {"academy.Matching Join Title": ""}))
        self.assertIsNone(self.plugin.prepare_profile_edit(config, {}, command, updated))

        legacy = {"Academy": {**native["Academy"], "Matching Password": "",
                              "Accept/Invite List": [], "Assistant": True, "Invite All": 1}}
        legacy_fields = self.plugin.academy_fields(legacy)
        self.assertEqual(legacy_fields["academy.matching_role"], "conflict")
        self.assertEqual(legacy_fields["academy.list_status"], "empty")
        self.assertNotIn("academy.invite_mode", legacy_fields)
        self.assertIsNone(self.plugin.prepare_profile_edit(config, {}, command, legacy))
        self.assertIsNone(self.plugin.edit_academy(legacy, legacy_fields, {"academy.Matching Require Password": True}))

    def test_exchange_projects_only_the_saved_rejection_switch(self):
        fields_path = Path(__file__).resolve().parents[2] / "backend" / "src" / "exchange-fields.json"
        field, = json.loads(fields_path.read_text())
        key = field["key"]
        self.assertEqual(key, "inventory.Reject Exchange Requests")
        self.assertEqual(field["unit"], "toggle")
        native = {"Inventory": {"Reject Exchange Requests": False, "Show requests": True},
                  "Party": {"Taxi Exchange Message": "local-fixture"}}
        self.plugin.get_profile.return_value = "Hunt"
        path = self.root / "Legion_Blade.Hunt.json"
        path.write_text(json.dumps(native))
        config = {**self.config, "command_characters": [
            {"server": "Legion", "name": "Blade", "settings": ["exchange"]},
        ]}
        with patch.object(self.plugin, "post") as post, patch.object(self.plugin.phBot, "set_profile", create=True):
            report = self.plugin.collect(self.plugin.get_character_data())
            report["bot_controls"] = True
            self.plugin.publish(config, report, {}, protection=(str(path), path.name))
            frame = next(call.args[1] for call in post.call_args_list if len(call.args) >= 3 and call.args[2] == "exchange")
        self.assertEqual(frame["values"], {key: False})
        self.assertEqual(report["exchange_edit_keys"], [key])
        self.assertEqual(frame["revision"], report["exchange_edit_revision"])
        command = {"action": "set_exchange", "parameters": {
            "profile": "Hunt", "expected_revision": frame["revision"], "changes": {key: True},
        }}
        desired, updated = self.plugin.prepare_profile_edit(config, {}, command, native)
        self.assertEqual(desired, {key: True})
        self.assertEqual(updated, {**native, "Inventory": {"Reject Exchange Requests": True, "Show requests": True}})
        self.assertIsNone(self.plugin.prepare_profile_edit(config, {}, command, updated))
        self.assertIsNone(self.plugin.edit_exchange(native, {key: False}, {key: 1}))
        self.assertIsNone(self.plugin.exchange_fields({"Inventory": {"Reject Exchange Requests": 0}}))

    def test_stall_options_publish_only_observed_fields_and_preserve_native_rules(self):
        fields_path = Path(__file__).resolve().parents[2] / "backend" / "src" / "stall-option-fields.json"
        catalog = json.loads(fields_path.read_text())
        self.assertEqual({field["key"]: (field["unit"], field.get("max")) for field in catalog},
                         {f"stall.{key}": rule for key, rule in self.plugin.STALL_OPTION_FIELDS["stall"].items()})
        native = {"Stall": {"Automatic Stall": False, "Count": 0, "Title": "Fixture title", "Greeting": "",
                            "ChatMessage": "", "Execute Script First": False, "Stall No Refill": False,
                            "Items": {"private-fixture": True}, "Consignment": {"local-fixture": 1}},
                  "Auction": {"AutoListStall": True}}
        self.plugin.get_profile.return_value = "Hunt"
        path = self.root / "Legion_Blade.Hunt.json"
        path.write_text(json.dumps(native))
        config = {**self.config, "command_characters": [
            {"server": "Legion", "name": "Blade", "settings": ["stall_options"]},
        ]}
        with patch.object(self.plugin, "post") as post, patch.object(self.plugin.phBot, "set_profile", create=True):
            report = self.plugin.collect(self.plugin.get_character_data())
            report["bot_controls"] = True
            self.plugin.publish(config, report, {}, protection=(str(path), path.name))
            frame = next(call.args[1] for call in post.call_args_list if len(call.args) >= 3 and call.args[2] == "stall_options")
        observed = self.plugin.stall_option_fields(native)
        self.assertEqual(frame["values"], observed)
        self.assertEqual(set(observed), {field["key"] for field in catalog})
        self.assertEqual(report["stall_options_edit_keys"], sorted(observed))
        self.assertEqual(frame["revision"], report["stall_options_edit_revision"])
        self.assertNotIn("private-fixture", json.dumps(frame))
        self.assertNotIn("local-fixture", json.dumps(frame))
        changes = {"stall.Automatic Stall": True, "stall.Count": 1000, "stall.Title": ""}
        command = {"action": "set_stall_options", "parameters": {
            "profile": "Hunt", "expected_revision": frame["revision"], "changes": changes,
        }}
        desired, updated = self.plugin.prepare_profile_edit(config, {}, command, native)
        self.assertEqual(desired, {**observed, **changes})
        self.assertEqual(updated, {**native, "Stall": {**native["Stall"], "Automatic Stall": True,
                                                        "Count": 1000, "Title": ""}})
        self.assertIsNone(self.plugin.prepare_profile_edit(config, {}, command, updated))
        for invalid in ({"stall.Count": 1001}, {"stall.Count": False}, {"stall.Items": {}},
                        {"stall.Greeting": "🧪" * 128}, {"stall.ChatMessage": "line\nbreak"}):
            self.assertIsNone(self.plugin.edit_stall_options(native, observed, invalid))
        self.assertEqual(self.plugin.stall_option_fields({"Stall": {"Count": "0", "Title": ""}}),
                         {"stall.Title": ""})

    def test_pet_settings_publish_and_edit_active_native_sections(self):
        fields_path = Path(__file__).resolve().parents[2] / "backend" / "src" / "pet-fields.json"
        catalog = json.loads(fields_path.read_text())
        self.assertEqual(
            {field["key"]: (field["unit"], field.get("max")) for field in catalog},
            {f"{prefix}.{key}": rule for prefix, fields in self.plugin.PET_FIELDS.items()
             for key, rule in fields.items()},
        )
        native = {
            "Attack Pet": {"UseAttackPet": True, "AutoReviveAttackPet": False, "MaxGrassOfLife": 3,
                           "Attack Radius": 50, "FellowPetSPRecall": False, "Internal": "local-fixture"},
            "Fellow Pet": {"Unique Skills": False, "Readied Skills": True, "Use Growth Potion": False},
            "Other": {"UseAttackPet": False},
        }
        self.plugin.get_profile.return_value = "Hunt"
        path = self.root / "Legion_Blade.Hunt.json"
        path.write_text(json.dumps(native))
        config = {**self.config, "command_characters": [{"server": "Legion", "name": "Blade", "settings": ["pet"]}]}
        with patch.object(self.plugin, "post") as post, patch.object(self.plugin.phBot, "set_profile", create=True):
            report = self.plugin.collect(self.plugin.get_character_data())
            report["bot_controls"] = True
            self.plugin.publish(config, report, {}, protection=(str(path), path.name))
            frame = next(call.args[1] for call in post.call_args_list if len(call.args) >= 3 and call.args[2] == "pet")
        observed = self.plugin.pet_fields(native)
        self.assertEqual(frame["values"], observed)
        self.assertEqual(frame["revision"], report["pet_edit_revision"])
        self.assertEqual(report["pet_edit_keys"], sorted(observed))
        self.assertNotIn("local-fixture", json.dumps(frame))

        changes = {"attack.MaxGrassOfLife": 0, "attack.AutoReviveAttackPet": True, "attack.Attack Radius": 1000,
                   "attack.FellowPetSPRecall": True, "fellow.Unique Skills": True, "fellow.Use Growth Potion": True}
        command = {"action": "set_pet", "parameters": {"profile": "Hunt", "expected_revision": frame["revision"],
                                                       "changes": changes}}
        desired, updated = self.plugin.prepare_profile_edit(config, {}, command, native)
        self.assertEqual(desired, {**observed, **changes})
        self.assertEqual(updated, {
            **native, "Attack Pet": {**native["Attack Pet"], "MaxGrassOfLife": 0, "AutoReviveAttackPet": True,
                                     "Attack Radius": 1000, "FellowPetSPRecall": True},
            "Fellow Pet": {**native["Fellow Pet"], "Unique Skills": True, "Use Growth Potion": True},
        })
        self.assertIsNone(self.plugin.prepare_profile_edit(config, {}, command, updated))
        for invalid in ({"attack.Attack Radius": 1001}, {"attack.MaxGrassOfLife": False},
                        {"attack.AutoSummonAttackPet": True}, {"fellow.Use Growth Potion": 1}):
            self.assertIsNone(self.plugin.edit_pet(native, observed, invalid))
        self.assertEqual(self.plugin.pet_fields({"Fellow Pet": {"Unique Skills": True}}), {"fellow.Unique Skills": True})

    def test_party_settings_preserve_native_lists_flags_and_unrelated_values(self):
        fields_path = Path(__file__).resolve().parents[2] / "backend" / "src" / "party-fields.json"
        catalog = json.loads(fields_path.read_text())
        self.assertEqual(
            {field["key"]: (field["unit"], field.get("max")) for field in catalog if field["unit"] != "choice"},
            {f"{prefix}.{key}": rule for prefix, fields in self.plugin.PARTY_FIELDS.items()
             for key, rule in fields.items()},
        )
        self.assertEqual(
            {field["key"] for field in catalog if any(not choice.get("read_only")
                                                      for choice in field.get("choices", []))},
            self.plugin.PARTY_MODES.keys() | {self.plugin.PARTY_DISTRIBUTION},
        )
        native = {"Party": {
            "Accept All Invites": True, "Accept Invites From List": True, "AutoAcceptParty": False,
            "Invite All Players": False, "Invite From List": False,
            "Accept Delay": 0, "LeaveIfLeaderNotInList": True, "LeaveIfLeaderIsInTrainingArea": False,
            "InviteList": ["^(Cleric|Bard)$", "^Leader$"], "Party Leader Names": ["Leader"],
            "Matching Player Name": "", "Password": "fixture", "PartyInviteType": 3,
            "MatchingTitle": "Forming", "Matching Join Title": "Joining", "DoNotRemoveMatching": False,
            "matchingStartLvl": 1, "matchingEndLvl": 140,
        }, "Other": {"foo": 7}}
        current = self.plugin.party_fields(native)
        self.assertEqual(current["party.accept_mode"], "conflict")
        self.assertEqual(current["party.invite_mode"], "unset")
        self.assertEqual(current["party.leave_mode"], "unlisted_leader")
        self.assertNotIn("party.Password", current)
        changes = {
            "party.accept_mode": "listed", "party.invite_mode": "all",
            "party.InviteList": ["^NewName$", "^(Cleric|Bard)$"],
            "party.Party Leader Names": ["NewName"], "party.Matching Player Name": "NewName",
            "party.leave_mode": "training_area", "party.Accept Delay": 3600, "party.DoNotRemoveMatching": True,
            "party.MatchingTitle": "🚀" * 32, "party.Matching Join Title": "", "party.matchingEndLvl": 255,
        }
        session = self.plugin.game_session_id(self.plugin.game_epoch)
        revision = self.plugin.party_settings_revision(session, "Hunt", current)
        command = {"action": "set_party", "parameters": {"profile": "Hunt", "expected_revision": revision,
                                                        "changes": changes}}
        desired, updated = self.plugin.prepare_profile_edit(self.config, {}, command, native)
        self.assertEqual(desired, {**current, **changes})
        self.assertEqual(updated["Party"], {
            **native["Party"], "Accept All Invites": False, "Invite All Players": True,
            "InviteList": changes["party.InviteList"], "Party Leader Names": ["NewName"],
            "Matching Player Name": "NewName",
            "LeaveIfLeaderNotInList": False, "LeaveIfLeaderIsInTrainingArea": True, "Accept Delay": 3600,
            "MatchingTitle": "🚀" * 32, "Matching Join Title": "", "DoNotRemoveMatching": True, "matchingEndLvl": 255,
        })
        self.assertEqual(updated["Other"], native["Other"])
        self.assertTrue(native["Party"]["Accept All Invites"])
        for invalid in (
            {"party.accept_mode": "conflict"}, {"party.InviteList": [".*"]},
            {"party.InviteList": ["^(Cleric|Bard)$"] * 2}, {"party.Party Leader Names": ["^Player$"]},
            {"party.Matching Player Name": "Player 1"}, {"party.Password": "changed"},
            {"party.MatchingTitle": "🚀" * 33}, {"party.Matching Join Title": "A\nB"}, {"party.Accept Delay": 3601},
            {"party.matchingEndLvl": 0}, {"party.matchingStartLvl": 141}, {"party.matchingStartLvl": 25, "party.matchingEndLvl": 20},
            {"party.leave_mode": "unset"},
        ):
            self.assertIsNone(self.plugin.edit_party(native, current, invalid))
        self.assertIsNone(self.plugin.prepare_profile_edit(self.config, {}, command, updated))
        partial = {"Party": {"Accept All Invites": True, "AutoInviteParty": False}}
        self.assertEqual(self.plugin.party_fields(partial), {"party.AutoInviteParty": False})
        incomplete = {"Party": {"matchingStartLvl": 3, "MatchingTitle": "Old profile"}}
        incomplete_fields = self.plugin.party_fields(incomplete)
        self.assertIsNone(self.plugin.edit_party(incomplete, incomplete_fields, {"party.matchingStartLvl": 5}))
        self.assertIsNotNone(self.plugin.edit_party(incomplete, incomplete_fields, {"party.MatchingTitle": "Updated"}))

    def test_matching_password_edits_recheck_exact_native_state_and_keep_other_fields(self):
        plugin = self.plugin
        session = plugin.game_session_id(plugin.game_epoch)
        native = {"Party": {"Password": "local party fixture", "Require Password": True, "InviteList": ["^Blade$"]},
                  "Academy": {"Matching Password": "local academy fixture", "Matching Require Password": False}}

        def command(panel, saved, password):
            return {"action": f"set_{panel}", "matching_password": password,
                    "parameters": {"profile": "Hunt", "password_change": "replace" if password else "clear",
                                   "expected_revision": plugin.matching_password_revision(session, "Hunt", panel, saved)}}

        replacement = "passphrase 船"  # A native string, without normalizing its code points.
        change = command("party", native, replacement)
        expected, updated = plugin.prepare_profile_edit(self.config, {}, change, native)
        self.assertEqual(updated, {**native, "Party": {**native["Party"], "Password": replacement}})
        self.assertEqual(expected, plugin.matching_password_revision(session, "Hunt", "party", updated))
        self.assertNotIn(replacement, json.dumps(plugin.party_fields(updated)))
        self.assertIsNone(plugin.prepare_profile_edit(self.config, {}, change, updated))
        self.assertIsNone(plugin.prepare_profile_edit(self.config, {}, command("party", native, ""), native))
        for invalid in ("   ", "bad\nvalue", "🚀" * 33):
            self.assertIsNone(plugin.prepare_profile_edit(self.config, {}, command("party", native, invalid), native))

        clear = command("academy", native, "")
        _, emptied = plugin.prepare_profile_edit(self.config, {}, clear, native)
        self.assertEqual(emptied, {**native, "Academy": {**native["Academy"], "Matching Password": ""}})
        self.assertEqual(plugin.academy_fields(emptied)["academy.password_status"], "missing")
        required = {**native, "Academy": {**native["Academy"], "Matching Require Password": True}}
        self.assertIsNone(plugin.prepare_profile_edit(self.config, {}, clear, required))
        legacy = {**native, "Academy": {"Matching Require Password": False}}
        self.assertIsNone(plugin.matching_password_revision(session, "Hunt", "academy", legacy))
        self.assertIsNone(plugin.prepare_profile_edit(self.config, {}, clear, legacy))

    def test_party_type_round_trips_v_sro_sharing_bits_and_preserves_invitation_policy(self):
        mapping = {
            0: "exp_distribution_items_distribution", 1: "exp_share_items_distribution",
            2: "exp_distribution_items_share", 3: "exp_share_items_share",
        }
        native = {"Party": {"PartyInviteType": 3, "PartyAllowInvite": False, "Party Leader Names": ["Leader"]},
                  "Union Party": {"UnionPartyType": 0}}
        with patch.object(self.plugin.phBot, "get_locale", create=True, return_value=self.plugin.VSRO):
            for code, choice in mapping.items():
                source = {**native, "Party": {**native["Party"], "PartyInviteType": code}}
                current = self.plugin.party_fields(source)
                self.assertEqual(current["party.distribution"], choice)
                legacy, extension = self.plugin.party_distribution_upload(current)
                self.assertEqual(legacy["party.distribution"], choice if code == 3 else "unrecognized")
                self.assertFalse(legacy["party.PartyAllowInvite"])
                self.assertEqual(extension, {"party_distribution": choice})
                for next_code, next_choice in mapping.items():
                    changes = {"party.distribution": next_choice}
                    if next_code == code:
                        self.assertIsNone(self.plugin.edit_party(source, current, changes))
                    else:
                        desired, updated = self.plugin.edit_party(source, current, changes)
                        self.assertEqual(desired, {**current, "party.distribution": next_choice})
                        self.assertEqual(updated, {**source, "Party": {**source["Party"], "PartyInviteType": next_code}})
            for code in (-1, 4, 7):
                unknown = {"Party": {**native["Party"], "PartyInviteType": code}}
                fields = self.plugin.party_fields(unknown)
                self.assertEqual(fields["party.distribution"], "unrecognized")
                self.assertEqual(self.plugin.party_distribution_upload(fields), (fields, {}))
                self.assertIsNone(self.plugin.edit_party(unknown, fields, {"party.distribution": "exp_share_items_share"}))
                desired, updated = self.plugin.edit_party(unknown, fields, {"party.PartyAllowInvite": True})
                self.assertEqual(desired, {**fields, "party.PartyAllowInvite": True})
                self.assertEqual(updated["Party"], {**unknown["Party"], "PartyAllowInvite": True})
            for value in (None, False, "3"):
                self.assertIsNone(self.plugin.party_fields({"Party": {"PartyInviteType": value}}))
            self.assertIsNone(self.plugin.party_fields({"Party": {}}))
            current = self.plugin.party_fields(native)
            for value in ("unrecognized", 1, [], None):
                self.assertIsNone(self.plugin.edit_party(native, current, {"party.distribution": value}))
        with patch.object(self.plugin.phBot, "get_locale", create=True, return_value=0):
            self.assertEqual(self.plugin.party_fields(native)["party.distribution"], "unrecognized")
            self.assertIsNone(self.plugin.edit_party(native, current, {"party.distribution": mapping[0]}))

    def test_union_party_settings_publish_and_keep_lists_independent(self):
        native = {"Party": {"InviteList": ["^Leader$"]}, "Union Party": {
            "AcceptUnionPartyInvites": False, "AutoUnionPartyInvite": True, "UnionPartyType": 7,
            "UnionPartyInvite": [], "UnionPartyAccept": ["^(Bard|Cleric)$"], "Unmapped": True,
        }}
        current = self.plugin.party_fields(native)
        self.assertEqual(current["union.distribution"], "unrecognized")
        default = {"Union Party": {**native["Union Party"], "UnionPartyType": 0}}
        with patch.object(self.plugin.phBot, "get_locale", create=True, return_value=self.plugin.VSRO):
            self.assertEqual(self.plugin.party_fields(default)["union.distribution"], "exp_free_items_random")
        self.assertEqual(self.plugin.party_fields(default)["union.distribution"], "unrecognized")
        changes = {"union.AcceptUnionPartyInvites": True, "union.AutoUnionPartyInvite": False,
                   "union.UnionPartyInvite": ["^Leader$"], "union.UnionPartyAccept": ["^Bard$", "^(Bard|Cleric)$"]}

        self.plugin.get_profile.return_value = "Hunt"
        path = self.root / "Legion_Blade.Hunt.json"
        path.write_text(json.dumps(native))
        config = {**self.config, "command_characters": [{"server": "Legion", "name": "Blade", "settings": ["party"]}]}
        with patch.object(self.plugin, "post") as post, patch.object(self.plugin.phBot, "set_profile", create=True):
            report = self.plugin.collect(self.plugin.get_character_data())
            report["bot_controls"] = True
            self.plugin.publish(config, report, {}, protection=(str(path), path.name))
            frame = next(call.args[1] for call in post.call_args_list if len(call.args) >= 3 and call.args[2] == "party")
        self.assertEqual(frame["values"], current)
        self.assertEqual(frame["revision"], report["party_edit_revision"])
        self.assertEqual(report["party_edit_keys"], sorted(current))

        command = {"action": "set_party", "parameters": {"profile": "Hunt", "expected_revision": frame["revision"],
                                                        "changes": changes}}
        desired, updated = self.plugin.prepare_profile_edit(config, {}, command, native)
        self.assertEqual(desired, {**current, **changes})
        self.assertEqual(updated, {**native, "Union Party": {
            "AcceptUnionPartyInvites": True, "AutoUnionPartyInvite": False, "UnionPartyType": 7,
            "UnionPartyInvite": ["^Leader$"], "UnionPartyAccept": ["^Bard$", "^(Bard|Cleric)$"], "Unmapped": True,
        }})
        self.assertIsNone(self.plugin.edit_party(native, current, {"union.distribution": "exp_free_items_random"}))
        self.assertIsNone(self.plugin.edit_party(native, current, {"union.UnionPartyInvite": ["^(Bard|Cleric)$"]}))
        self.assertIsNone(self.plugin.prepare_profile_edit(config, {}, command, updated))
        self.assertEqual(self.plugin.party_fields({"Union Party": {"UnionPartyType": False,
                         "UnionPartyInvite": [{"pattern": "Bard"}], "AutoUnionPartyInvite": False}}),
                         {"union.AutoUnionPartyInvite": False})

    def test_taxi_settings_edit_both_native_sections_without_changing_party_rules(self):
        native = {
            "Taxi": {"Cost": 1_000_000, "Kick": False, "Auto Add": False, "Auto Blacklist": False,
                     "Blacklist After": 1, "Blacklist": ["Passenger"], "Other": 7},
            "Party": {"Taxi Exchange Message": "Pay %0 gold", "Taxi Kick Message": "%0 minutes left",
                      "Taxi Kick Delay": 5, "InviteList": ["^Leader$"]},
        }
        current = self.plugin.party_fields(native)
        changes = {"taxi.Cost": 100_000_000_000, "taxi.Kick": True, "taxi.Auto Add": True,
                   "taxi.Auto Blacklist": True, "taxi.Blacklist After": 1000, "taxi.Blacklist": ["AnotherPassenger"],
                   "party.Taxi Exchange Message": "Exchange %0 gold", "party.Taxi Kick Message": "🚀" * 100,
                   "party.Taxi Kick Delay": 1440}
        desired, updated = self.plugin.edit_party(native, current, changes)
        self.assertEqual(desired, {**current, **changes})
        self.assertEqual(updated, {
            "Taxi": {"Cost": 100_000_000_000, "Kick": True, "Auto Add": True, "Auto Blacklist": True,
                     "Blacklist After": 1000, "Blacklist": ["AnotherPassenger"], "Other": 7},
            "Party": {"Taxi Exchange Message": "Exchange %0 gold", "Taxi Kick Message": "🚀" * 100,
                      "Taxi Kick Delay": 1440, "InviteList": ["^Leader$"]},
        })
        for invalid in ({"taxi.Cost": 100_000_000_001}, {"party.Taxi Kick Delay": 1441},
                        {"taxi.Blacklist After": 1001}, {"party.Taxi Exchange Message": "🚀" * 101},
                        {"taxi.Blacklist": ["^Passenger$"]}, {"taxi.Blacklist": ["Passenger"] * 2}):
            self.assertIsNone(self.plugin.edit_party(native, current, invalid))
        legacy = {"Party": {"Taxi Kick Delay": 0}}
        fields = self.plugin.party_fields(legacy)
        self.assertEqual(fields, {"party.Taxi Kick Delay": 0})
        self.assertIsNone(self.plugin.edit_party(legacy, fields, {"taxi.Kick": True}))

    def test_party_summon_and_matching_switches_preserve_local_password(self):
        native = {"Party": {"PartySelectOnSpawn": False, "Block Players": False, "Accept FGW": False,
                            "Require Password": False, "Password": "native-only-fixture"},
                  "Union Party": {"AutoUnionPartyInvite": True}}
        fields = self.plugin.party_fields(native)
        self.assertEqual(fields["party.password_status"], "configured")
        self.assertNotIn("native-only-fixture", json.dumps(fields))
        changes = {"party.PartySelectOnSpawn": True, "party.Block Players": True,
                   "party.Accept FGW": True, "party.Require Password": True}
        desired, updated = self.plugin.edit_party(native, fields, changes)
        self.assertEqual(desired, {**fields, **changes})
        self.assertEqual(updated, {**native, "Party": {**native["Party"], "PartySelectOnSpawn": True,
                         "Block Players": True, "Accept FGW": True, "Require Password": True}})
        self.assertIsNone(self.plugin.edit_party(native, fields, {"party.Password": "replacement"}))
        self.assertIsNone(self.plugin.edit_party(native, fields, {"party.password_status": "missing"}))

        empty = {"Party": {"Require Password": False, "Password": ""}}
        empty_fields = self.plugin.party_fields(empty)
        self.assertEqual(empty_fields["party.password_status"], "missing")
        self.assertIsNone(self.plugin.edit_party(empty, empty_fields, {"party.Require Password": True}))
        legacy = {"Party": {"Require Password": True}}
        legacy_fields = self.plugin.party_fields(legacy)
        self.assertEqual(legacy_fields, {"party.Require Password": True})
        self.assertEqual(self.plugin.edit_party(legacy, legacy_fields, {"party.Require Password": False}),
                         ({"party.Require Password": False}, {"Party": {"Require Password": False}}))

    def test_trace_settings_keep_target_local_and_preserve_legacy_distances(self):
        fields_file = Path(__file__).resolve().parents[2] / "backend" / "src" / "trace-fields.json"
        catalog = json.loads(fields_file.read_text())
        self.assertEqual(
            {field["key"]: (field["unit"], field.get("max")) for field in catalog},
            {f"{prefix}.{key}": rule for prefix, fields in self.plugin.TRACE_FIELDS.items()
             for key, rule in fields.items()},
        )
        native = {"Trace": {
            "Attack Monsters": False, "Attack Monsters All": False, "Game": True, "Distance": 12.5,
            "Buffs": True, "Party Buffs": False, "Pick": True, "Name": "FixtureTarget",
        }, "Other": {"foo": 7}}
        current = self.plugin.trace_fields(native)
        self.assertEqual(len(current), 7)
        self.assertEqual(current["trace.Distance"], 12.5)
        self.assertNotIn("trace.Name", current)
        changes = {"trace.Distance": 1000, "trace.Party Buffs": True}
        session = self.plugin.game_session_id(self.plugin.game_epoch)
        revision = self.plugin.trace_revision(session, "Hunt", current)
        command = {"action": "set_trace", "parameters": {
            "profile": "Hunt", "expected_revision": revision, "changes": changes,
        }}
        values, updated = self.plugin.prepare_profile_edit(self.config, {}, command, native)
        self.assertEqual(values, {**current, **changes})
        self.assertEqual(updated, {**native, "Trace": {**native["Trace"], "Distance": 1000, "Party Buffs": True}})
        for invalid in (
            {"trace.Distance": 14.5}, {"trace.Distance": -1}, {"trace.Distance": 1001},
            {"trace.Distance": True}, {"trace.Pick": 0}, {"trace.Name": "Another"},
        ):
            self.assertIsNone(self.plugin.edit_trace(native, current, invalid))
        self.assertIsNone(self.plugin.prepare_profile_edit(self.config, {}, command, updated))
        self.assertIsNone(self.plugin.edit_trace(native, {"trace.Buffs": True}, {"trace.Distance": 5}))
        rounded = self.plugin.trace_fields({"Trace": {"Distance": 0.0}})
        self.assertIs(type(rounded["trace.Distance"]), int)

    def test_auto_configure_edits_only_observed_root_and_nested_booleans(self):
        catalog = Path(__file__).resolve().parents[2] / "backend" / "src" / "auto-configure-fields.json"
        self.assertEqual(
            {field["key"]: field["unit"] for field in json.loads(catalog.read_text())},
            {f"{prefix}.{name}": unit for prefix, fields in self.plugin.AUTO_CONFIGURE_FIELDS.items()
             for name, (unit, _) in fields.items()},
        )
        native = {
            "Auto Configure": False, "Shared Pick Filter": False,
            "Auto Configure Options": {"Attacks And Buffs Only": True, "Script Buffs": False, "Unknown": "keep"},
            "Loop": {"Skip Town Script": True},
        }
        current = self.plugin.auto_configure_fields(native)
        self.assertEqual(current, {
            "options.Auto Configure": False, "options.Shared Pick Filter": False,
            "configure.Attacks And Buffs Only": True, "configure.Script Buffs": False,
        })
        session = self.plugin.game_session_id(self.plugin.game_epoch)
        changes = {"options.Auto Configure": True, "options.Shared Pick Filter": True, "configure.Script Buffs": True}
        command = {"action": "set_auto_configure", "parameters": {
            "profile": "Hunt", "expected_revision": self.plugin.auto_configure_revision(session, "Hunt", current),
            "changes": changes,
        }}
        observed, saved = self.plugin.prepare_profile_edit(self.config, {}, command, native)
        self.assertEqual(observed, {**current, **changes})
        self.assertEqual(saved, {
            **native, "Auto Configure": True, "Shared Pick Filter": True,
            "Auto Configure Options": {**native["Auto Configure Options"], "Script Buffs": True},
        })
        self.assertIsNone(self.plugin.prepare_profile_edit(self.config, {}, command, saved))
        self.assertIsNone(self.plugin.edit_auto_configure(native, current, {"options.Shared Pick Filter": 1}))
        legacy = {"Auto Configure": False, "Auto Configure Options": []}
        self.assertEqual(self.plugin.auto_configure_fields(legacy), {"options.Auto Configure": False})
        self.assertIsNone(self.plugin.edit_auto_configure(
            legacy, self.plugin.auto_configure_fields(legacy), {"configure.Script Buffs": True}
        ))
        for invalid in ({}, {"Auto Configure": {}}, {"Auto Configure": "false"}):
            self.assertIsNone(self.plugin.auto_configure_fields(invalid))

    def test_profile_restore_keeps_backup_contents_local_and_rechecks_the_handoff(self):
        from uuid import uuid4

        target = {"server": "Legion", "name": "Blade"}
        config = {**self.config, "command_characters": [{**target, "settings": ["profile_restore"]}]}
        self.plugin.CONFIG.write_text(json.dumps(config))
        me = self.plugin.get_character_data()
        scope = self.plugin.event_scope(config, "Legion", "Blade", me["account_id"])
        self.plugin.active_game_frame = (scope, int(time.time()))
        self.plugin.get_profile.return_value = "Hunt"
        base = self.root / "Legion_Blade.Hunt.json"
        hold = self.root / "Legion_Blade.SrosterMasteryWrite.json"
        other = self.root / "Legion_Blade.Patrol_Field.json"
        backup_dir = self.root / "Backup"
        backup_dir.mkdir()
        dated = backup_dir / "Legion_Blade.Patrol_Field_2026-11-28.json"
        initial = {"Auto Configure": False, "version": 1, "Local": {"Notes": "before restore"}}
        backup = {"Auto Configure": True, "version": 1, "Local": {"Notes": "backup data stays on Windows"}}
        base.write_text(json.dumps(initial))
        other.write_text(json.dumps({"exists": "untouched"}))
        dated.write_text(json.dumps(backup))
        (backup_dir / "Legion_Blade_2026-11-25.json").write_text(json.dumps(initial))
        (backup_dir / "Legion_Blade2.Patrol_2026-11-29.json").write_text(json.dumps(backup))
        (backup_dir / "Legion_Blade.SrosterMasteryWrite_2026-11-30.json").write_text(json.dumps(backup))
        (backup_dir / "Legion_Blade.Broken_2026-11-31.json").write_text(json.dumps(backup))
        (backup_dir / "Legion_Blade.Broken_2026-11-29.json").write_text('{"broken": NaN}')

        def switch(profile):
            self.plugin.get_profile.return_value = profile
            path.return_value = str(hold if profile == self.plugin.PROFILE_HOLD else base)
            return True

        def report(publisher):
            data = self.plugin.collect(me)
            data["bot_controls"] = True
            self.plugin.publish(publisher, data, {}, protection=(str(base), base.name))
            return data.get("profile_backups")

        def restore(revision, choice, profile="Hunt"):
            command = {**target, "action": "restore_profile_backup", "id": str(uuid4()),
                       "expires": int(time.time()) + 50, "_local_session": (scope, self.plugin.game_epoch),
                       "parameters": {"profile": profile, "expected_revision": revision, "backup_id": choice}}
            self.plugin.pending.put((config, target, command))
            self.plugin.handle_command()
            return command["id"]

        with patch.object(self.plugin.phBot, "set_profile", create=True, side_effect=switch) as toggle, \
             patch.object(self.plugin.phBot, "get_config_path", create=True, return_value=str(base)) as path, \
             patch.object(self.plugin, "post"), patch.object(self.plugin.threading, "Thread") as worker:
            self.assertIsNone(report({**self.config, "gameplay_writes": False}))
            catalog = report(config)
            choices = catalog["choices"]
            self.assertEqual([(choice["profile"], choice["date"]) for choice in choices],
                             [("Patrol_Field", "2026-11-28"), ("", "2026-11-25")])
            self.assertTrue(all(set(choice) == {"profile", "date", "id"} for choice in choices))
            self.assertNotIn("backup data stays on Windows", json.dumps(catalog))
            self.assertNotIn(".json", json.dumps(catalog))
            revision, choice = catalog["revision"], choices[0]["id"]

            for bad_revision, bad_choice, profile in (
                ("0" * 64, choice, "Hunt"), (revision, "../native.json", "Hunt"), (revision, choice, "Patrol_Field"),
            ):
                rejected = restore(bad_revision, bad_choice, profile)
                self.assertEqual(worker.call_args.kwargs["args"], (config, target, rejected, False))
            toggle.assert_not_called()

            rejected = restore(revision, choice)
            dated.write_text(json.dumps({**backup, "changed": True}))
            self.assertTrue(self.plugin.profile_writer.tick())
            self.assertFalse(self.plugin.profile_writer.tick())
            self.assertEqual(worker.call_args.kwargs["args"], (config, target, rejected, False))
            self.assertEqual(json.loads(base.read_text()), initial)

            dated.write_text(json.dumps(backup))
            self.plugin.profile_writer.next_restore = 0
            confirmed = restore(revision, choice)
            self.assertTrue(self.plugin.profile_writer.tick())
            self.assertFalse(self.plugin.profile_writer.tick())
            self.assertEqual(worker.call_args.kwargs["args"], (config, target, confirmed, True))
            self.assertEqual(worker.call_args.kwargs["kwargs"]["expected_credential"], scope[-1])
            self.assertEqual(json.loads(base.read_text()), backup)
            self.assertEqual(json.loads(other.read_text()), {"exists": "untouched"})
            rollback = base.with_suffix(".json.sroster.bak")
            self.assertEqual(json.loads(rollback.read_text()), initial)
            self.assertFalse(hold.exists())
            self.assertEqual(self.plugin.get_profile(), "Hunt")

            old_times = toggle.call_count
            same = restore(report(config)["revision"], choice)
            self.assertEqual(worker.call_args.kwargs["args"], (config, target, same, True))
            self.assertEqual(toggle.call_count, old_times)
            self.assertEqual(json.loads(rollback.read_text()), initial)

    def test_bot_notifications_publish_booleans_and_prepare_only_observed_edits(self):
        catalog = Path(__file__).resolve().parents[2] / "backend" / "src" / "bot-notification-fields.json"
        self.assertEqual(
            {field["key"]: field["unit"] for field in json.loads(catalog.read_text())},
            {f"{prefix}.{key}": unit for prefix, fields in self.plugin.BOT_NOTIFICATION_FIELDS.items()
             for key, (unit, _) in fields.items()},
        )
        target = {"server": "Legion", "name": "Blade"}
        config = {**self.config, "command_characters": [{**target, "settings": ["bot_notifications"]}]}
        self.plugin.get_profile.return_value = "Hunt"
        path = self.root / "Legion_Blade.Hunt.json"
        native = {
            "Notification": {"Drop": True, "Chat Logging": False, "Notification Logging": 1,
                             "Hide Condition Skill Logs": True, "Contents": "private-fixture"},
            "Town": {"Return": {"Death": False}},
        }
        path.write_text(json.dumps(native))
        values = {"notification.Drop": True, "notification.Chat Logging": False,
                  "notification.Hide Condition Skill Logs": True}

        def publish(cfg, post):
            data = self.plugin.collect(self.plugin.get_character_data())
            data["bot_controls"] = True
            post.reset_mock()
            self.plugin.publish(cfg, data, {}, protection=(str(path), path.name))
            frames = [call.args[1] for call in post.call_args_list
                      if len(call.args) >= 3 and call.args[2] == "bot_notifications"]
            self.assertEqual(len(frames), 1)
            self.assertNotIn("private-fixture", json.dumps(frames[0]))
            return data, frames[0]

        with patch.object(self.plugin, "post") as post, patch.object(self.plugin.phBot, "set_profile", create=True):
            report, frame = publish(config, post)
            revision = report["bot_notifications_edit_revision"]
            self.assertEqual(report["bot_notifications_edit_keys"], sorted(values))
            self.assertEqual(frame["values"], values)
            self.assertEqual(frame["revision"], revision)
            read_only, frame = publish({**self.config, "gameplay_writes": False}, post)
            self.assertNotIn("bot_notifications_edit_revision", read_only)
            self.assertIsNone(frame["revision"])
            self.assertEqual(frame["values"], values)
            path.write_text("{}")
            _, frame = publish(config, post)
            self.assertIsNone(frame["values"])

        changes = {"notification.Drop": False, "notification.Chat Logging": True}
        command = {"action": "set_bot_notifications", "parameters": {
            "profile": "Hunt", "expected_revision": revision, "changes": changes,
        }}
        observed, updated = self.plugin.prepare_profile_edit(config, {}, command, native)
        self.assertEqual(observed, {**values, **changes})
        self.assertEqual(updated, {
            **native, "Notification": {**native["Notification"], "Drop": False, "Chat Logging": True},
        })
        self.assertIsNone(self.plugin.prepare_profile_edit(config, {}, command, updated))
        for bad in ({"notification.Drop": 0}, {"notification.Notification Logging": True},
                    {"notification.Contents": "new text"}):
            self.assertIsNone(self.plugin.edit_bot_notifications(native, values, bad))

    def test_town_settings_leave_purchase_rules_and_paths_alone(self):
        catalog_file = Path(__file__).resolve().parents[2] / "backend" / "src" / "town-fields.json"
        catalog = json.loads(catalog_file.read_text())
        self.assertEqual(
            {field["key"]: (field["unit"], field.get("max")) for field in catalog},
            {f"{prefix}.{key}": rule for prefix, fields in self.plugin.TOWN_FIELDS.items()
             for key, rule in fields.items()},
        )
        native = {
            "Loop": {"Skip Town Script": False, "Only Repair Equipped": True, "Script": {"Private": {}},
                     "Randomize Walk": False, "Randomize Walk Amount": 2, "Sell Excess Potions": True},
            "Town": {"Guild Storage Skip Nearby": False, "Guild Storage Enter Retry": 3,
                     "Ignore Slots": False, "Ignore Slots Count": 0, "Smart Town Loop": False,
                     "Return": {"Unrelated": True}},
            "GoldStorage": {"GoldKeep": True, "GoldKeepAmount": 50, "StoreGoldStorage": True, "Other": 3,
                            "TakeGoldStorage": False, "GoldStorage": 80, "StoreGoldGuildStorage": False,
                            "TakeGoldGuildStorage": True, "GoldGuildStorage": 0},
        }
        current = self.plugin.town_fields(native)
        changes = {"loop.Skip Town Script": True, "gold.GoldKeepAmount": 0, "gold.TakeGoldStorage": True,
                   "gold.GoldStorage": 0, "gold.StoreGoldGuildStorage": True, "gold.GoldGuildStorage": 100,
                   "town.Guild Storage Skip Nearby": True, "town.Guild Storage Enter Retry": 100,
                   "town.Ignore Slots Count": 200, "town.Smart Town Loop": True, "loop.Randomize Walk Amount": 0}
        desired, saved = self.plugin.edit_town(native, current, changes)
        self.assertEqual(desired, {**current, **changes})
        self.assertEqual(saved["Loop"], {**native["Loop"], "Skip Town Script": True, "Randomize Walk Amount": 0})
        self.assertEqual(saved["Town"], {**native["Town"], "Guild Storage Skip Nearby": True,
                                         "Guild Storage Enter Retry": 100, "Ignore Slots Count": 200,
                                         "Smart Town Loop": True})
        self.assertEqual(saved["GoldStorage"], {**native["GoldStorage"], "GoldKeepAmount": 0, "TakeGoldStorage": True,
                                                "GoldStorage": 0, "StoreGoldGuildStorage": True, "GoldGuildStorage": 100})
        self.assertIsNone(self.plugin.edit_town(native, current, {"gold.GoldKeepAmount": 2**53}))
        self.assertIsNone(self.plugin.edit_town(native, current, {"gold.GoldKeepAmount": False}))
        self.assertIsNone(self.plugin.edit_town(native, current, {"loop.Script": {}}))
        self.assertIsNone(self.plugin.edit_town(native, current, {"town.Ignore Slots Count": 201}))
        self.assertIsNone(self.plugin.edit_town(native, current, {"town.Guild Storage Enter Retry": -1}))
        self.assertIsNone(self.plugin.edit_town(native, current, {"loop.Randomize Walk Amount": 2.5}))
        self.assertIsNone(self.plugin.edit_town(native, current, {"town.Smart Town Loop": 1}))
        self.assertEqual(self.plugin.town_fields({"Loop": {"Only Repair Equipped": False}, "Town": []}),
                         {"loop.Only Repair Equipped": False})

    def test_pick_filter_changes_preserve_sibling_rules_and_unobserved_native_data(self):
        path = Path(__file__).resolve().parents[2] / "backend" / "src" / "pick-filter-fields.json"
        self.assertEqual(
            {field["key"]: (field["unit"], field.get("max")) for field in json.loads(path.read_text())},
            {f"{prefix}.{key}": rule for prefix, fields in self.plugin.PICK_FILTER_FIELDS.items()
             for key, rule in fields.items()},
        )
        profile = {
            "Pick": {
                "PickPet": True, "StorePlusAbove": 2, "PickInterval": 250,
                "Blues": {"Int": True, "Astral": False, "Foreign attribute": True},
                "SellBlues": {"Int": False, "HP/MP Regeneration": True, "Astral": "unavailable"},
                "Dismantle": {"White": False, "Plussed Value": 5, "Storage": False},
                "Dismantle Degree": {"1": False, "20": True, "21": True},
            },
            "GoldStorage": {"GoldKeep": False, "GoldKeepAmount": 0},
        }
        current = self.plugin.pick_filter_fields(profile)
        self.assertEqual(current, {
            "options.PickPet": True, "options.StorePlusAbove": 2,
            "store_blue.Int": True, "store_blue.Astral": False, "sell_blue.Int": False,
            "sell_blue.HP/MP Regeneration": True, "dismantle.White": False, "dismantle.Plussed Value": 5,
            "dismantle.Storage": False, "degree.1": False, "degree.20": True,
        })
        changes = {"options.StorePlusAbove": 0, "sell_blue.Int": True, "dismantle.White": True, "degree.20": False}
        session = self.plugin.game_session_id(self.plugin.game_epoch)
        command = {"action": "set_pick_filter", "parameters": {
            "profile": "Hunt", "expected_revision": self.plugin.pick_filter_revision(session, "Hunt", current),
            "changes": changes,
        }}
        observed, updated = self.plugin.prepare_profile_edit(self.config, {}, command, profile)
        self.assertEqual(observed, {**current, **changes})
        self.assertEqual(updated["Pick"], {
            **profile["Pick"], "StorePlusAbove": 0, "SellBlues": {**profile["Pick"]["SellBlues"], "Int": True},
            "Dismantle": {**profile["Pick"]["Dismantle"], "White": True},
            "Dismantle Degree": {**profile["Pick"]["Dismantle Degree"], "20": False},
        })
        self.assertEqual(updated["GoldStorage"], profile["GoldStorage"])
        self.assertIsNone(self.plugin.prepare_profile_edit(self.config, {}, command, updated))
        for bad in ({"degree.1": 0}, {"sell_blue.Astral": True}, {"dismantle.Plussed Value": 2**31}):
            self.assertIsNone(self.plugin.edit_pick_filter(profile, current, bad))
        self.assertIsNone(self.plugin.pick_filter_fields({"Pick": {"Blues": ["Int"]}}))

    def test_pick_rules_publish_only_enrolled_characters_and_allowlisted_item_columns(self):
        database = self.root / "Legion_Blade.db3"
        connection = sqlite3.connect(database)
        self.addCleanup(connection.close)
        connection.executescript("""
            CREATE TABLE pickfilter(id INTEGER PRIMARY KEY, name TEXT, type TEXT, level INTEGER,
                tid1 INTEGER, tid2 INTEGER, tid3 INTEGER, rare BOOLEAN, pick BOOLEAN, pet BOOLEAN,
                sell BOOLEAN, store BOOLEAN, storeguild BOOLEAN, sound TEXT);
            CREATE TABLE chat(message TEXT);
            INSERT INTO chat VALUES('private chat fixture');
            INSERT INTO pickfilter VALUES(18,'Fixture blade','ITEM_FIXTURE',10,1,6,0,0,1,0,NULL,1,0,'private path');
            INSERT INTO pickfilter VALUES(22,NULL,'ITEM_OTHER',0,NULL,NULL,NULL,NULL,3,NULL,0,0,0,NULL);
        """)
        expected = self.plugin.read_pick_rules("Legion", "Blade")
        self.assertEqual(expected[0], {
            "id": 18, "name": "Fixture blade", "code": "ITEM_FIXTURE", "level": 10,
            "tid1": 1, "tid2": 6, "tid3": 0, "rare": False, "pick": True,
            "pet_pick": False, "sell": None, "store": True, "store_guild": False, "ez_group": "weapons",
            "has_sound": True,
        })
        self.assertIsNone(expected[1]["pick"])
        self.assertNotIn("has_sound", expected[1])
        self.assertNotIn("take_quantity", expected[0])
        base_rows = [{key: value for key, value in row.items() if key != "has_sound"} for row in expected]
        with patch.object(self.plugin, "CHARACTER_RULE_BYTES", len(self.plugin.payload_bytes(base_rows)) + 2048):
            self.assertEqual(self.plugin.read_pick_rules("Legion", "Blade"), base_rows)
        self.assertIsNone(self.plugin.read_pick_rules("../Legion", "Blade"))
        self.assertIsNone(self.plugin.read_pick_rules("Legion", "Bard"))
        with patch.object(self.plugin, "PICK_RULE_LIMIT", 1):
            self.assertIsNone(self.plugin.read_pick_rules("Legion", "Blade"))

        blade = {"server": "Legion", "name": "Blade"}
        bard = {"server": "Legion", "name": "Bard"}
        self.assertEqual(self.plugin.pick_rule_access(self.config, bard), "off")
        self.assertEqual(self.plugin.pick_rule_access({**self.config, "pick_rule_characters": []}, blade), "off")
        legacy = {**self.config, "pick_rule_characters": [blade]}
        self.assertEqual(self.plugin.pick_rule_access(legacy, blade), "read_only")
        with patch.object(self.plugin, "post") as post, patch.object(self.plugin.time, "monotonic", return_value=10):
            data = self.plugin.collect(self.plugin.get_character_data())
            self.plugin.publish(self.config, data, {}, pick_rules_locale=self.plugin.VSRO)
            revision = data["pick_rules_revision"]
            self.assertTrue(data["pick_rules_ez"])
            self.assertNotIn("pick_rules_bulk_edit", data)
            frames = [call.args[1] for call in post.call_args_list if len(call.args) >= 3 and call.args[2] == "pick-rules"]
            self.assertEqual(frames, [{"server": "Legion", "name": "Blade", "at": data["at"],
                                       "revision": revision, "rows": expected}])
            self.assertNotIn("private", json.dumps(frames))
            post.reset_mock()
            self.plugin.publish(legacy, data, {})
            self.assertEqual(data["pick_rules_revision"], revision)
            self.assertNotIn("pick_rules_ez", data)
            self.assertFalse(any(len(call.args) >= 3 and call.args[2] == "pick-rules" for call in post.call_args_list))
            disabled = {**self.config, "pick_rule_access": [{**blade, "mode": "off"}]}
            self.plugin.publish(disabled, data, {})
            self.assertNotIn("pick_rules_revision", data)
            self.assertNotIn("pick_rules_source", data)
            self.assertIsNone(self.plugin.pick_rules.snapshot)
        self.assertEqual(connection.execute("SELECT message FROM chat").fetchone(), ("private chat fixture",))

    def test_shared_pick_filter_uses_the_active_locale_and_keeps_personal_rules_separate(self):
        personal = self.root / "Legion_Blade.db3"
        shared = self.root / "NativeFilterFixture.db3"
        other = self.root / "OtherFilterFixture.db3"
        for path in (personal, shared, other):
            with sqlite3.connect(path) as db:
                db.executescript("CREATE TABLE pickfilter(id INTEGER PRIMARY KEY,name TEXT,type TEXT,level INTEGER,"
                                 "tid1 INTEGER,tid2 INTEGER,tid3 INTEGER,rare INTEGER,pick INTEGER,pet INTEGER,"
                                 "sell INTEGER,store INTEGER,storeguild INTEGER);"
                                 "INSERT INTO pickfilter VALUES(18,'Fixture','ITEM_CH_BLADE_01_A',1,1,6,3,0,0,0,0,0,0);")
        native_profile = self.root / "Legion_Blade.Hunt.json"
        native_path = (str(native_profile), native_profile.name)
        target = {"server": "Legion", "name": "Blade"}
        locale = self.plugin.VSRO
        me = {**self.plugin.get_character_data(), "locale": locale}
        local_map = {str(locale): {"file": "Config/" + shared.name, "edit": True}}
        config = {**self.config, "pick_rule_characters": [target], "shared_pick_rules": local_map,
                  "command_characters": [{**target, "settings": ["pick_rules"]}]}
        scope = self.plugin.event_scope(config, me["server"], me["name"], me["account_id"])
        self.plugin.active_game_frame = (scope, int(time.time()))
        self.plugin.get_profile.return_value = "Hunt"

        def publish(settings=config, observed_locale=locale):
            data = self.plugin.collect(me)
            data["bot_controls"] = True
            self.plugin.publish(settings, data, {}, protection=native_path, pick_rules_locale=observed_locale)
            return data

        def edit(settings, params):
            command = {"parameters": params, "_local_session": (scope, self.plugin.game_epoch)}
            return self.plugin.change_pick_rules(settings, me, command)

        def flags():
            return [self.plugin.read_rule_database(path, self.plugin.project_pick_rules)[0]["pick"]
                    for path in (personal, shared, other)]

        with patch.object(self.plugin.phBot, "get_config_path", create=True, return_value=str(native_profile)), \
             patch.object(self.plugin, "post") as post, patch.object(self.plugin.time, "monotonic", return_value=20):
            native_profile.write_text(json.dumps({"Shared Pick Filter": False}))
            first = publish()
            self.assertEqual(first["pick_rules_source"], "personal")
            native_profile.write_text(json.dumps({"Shared Pick Filter": True}))
            missing = publish(observed_locale=locale + 1)
            self.assertEqual(missing["pick_rules_source"], "locale_shared")
            self.assertNotIn("pick_rules_revision", missing)
            self.assertNotIn("pick_rules_edit", missing)
            post.reset_mock()
            available = publish()
            self.assertEqual(available["pick_rules_source"], "locale_shared")
            self.assertNotEqual(available["pick_rules_revision"], first["pick_rules_revision"])
            self.assertTrue(available["pick_rules_edit"])
            frame = next(call.args[1] for call in post.call_args_list if len(call.args) > 2 and call.args[2] == "pick-rules/shared")
            self.assertEqual(frame["source"], "locale_shared")
            self.assertNotIn(shared.name, json.dumps(frame))
            params = {"profile": "Hunt", "expected_revision": available["pick_rules_revision"],
                      "scope": "locale_shared", "item_ids": [18], "changes": {"pick": True}}
            implicit = {key: value for key, value in params.items() if key != "scope"}
            self.assertFalse(edit(config, implicit))
            for path in (personal.name, "../" + shared.name, other.name):
                wrong = {**config, "shared_pick_rules": {str(locale): {"file": "Config/" + path, "edit": True}}}
                self.assertFalse(edit(wrong, params))
            view = {**config, "shared_pick_rules": {str(locale): {"file": "Config/" + shared.name}}}
            self.assertNotIn("pick_rules_edit", publish(view))
            self.assertFalse(edit(view, params))
            self.assertEqual(flags(), [False, False, False])
            self.assertTrue(edit(config, params))
            self.assertEqual(flags(), [False, True, False])
            native_profile.write_text(json.dumps({"Shared Pick Filter": False}))
            self.assertFalse(edit(config, params))
            self.assertEqual(publish()["pick_rules_revision"], first["pick_rules_revision"])
            native_profile.write_text("{}")
            unknown = publish()
            self.assertEqual(unknown["pick_rules_source"], "unconfirmed")
            self.assertNotIn("pick_rules_edit", unknown)

    def test_item_rule_command_rechecks_the_saved_personal_catalog_and_updates_only_selected_columns(self):
        from uuid import uuid4

        database = self.root / "Legion_Blade.db3"
        profile = self.root / "Legion_Blade.Hunt.json"
        connection = sqlite3.connect(database)
        self.addCleanup(connection.close)
        connection.executescript("""
            CREATE TABLE pickfilter(id INTEGER PRIMARY KEY, name TEXT, type TEXT, level INTEGER,
                tid1 INTEGER, tid2 INTEGER, tid3 INTEGER, rare BOOLEAN, pick BOOLEAN, pet BOOLEAN,
                sell BOOLEAN, store BOOLEAN, storeguild BOOLEAN, sound TEXT, drop_item BOOLEAN,
                takestorage BOOLEAN, takeguildstorage BOOLEAN, take_quantity INTEGER, quantity INTEGER);
            CREATE TABLE chat(message TEXT);
            INSERT INTO chat VALUES('private chat fixture');
            INSERT INTO pickfilter(id,pick,pet,sell,store,storeguild,sound,drop_item,takestorage,takeguildstorage,take_quantity,quantity)
            VALUES (18,1,0,0,1,0,'private path',0,0,1,73,150000),(22,0,1,0,0,1,'',0,0,1,0,2),
                   (31,1,0,NULL,1,0,NULL,NULL,NULL,0,NULL,2);
        """)
        target = {"server": "Legion", "name": "Blade"}
        config = self.config
        self.plugin.CONFIG.write_text(json.dumps(config))
        me = self.plugin.get_character_data()
        self.plugin.get_profile.return_value = "Hunt"
        scope = self.plugin.event_scope(config, "Legion", "Blade", me["account_id"])
        self.plugin.active_game_frame = (scope, int(time.time()))
        session = (scope, self.plugin.game_epoch)
        native_path = (str(profile), profile.name)

        def report(settings=config):
            data = self.plugin.collect(me)
            data["bot_controls"] = False
            self.plugin.publish(settings, data, {}, protection=native_path)
            return data

        def dispatch(params, claim=session, settings=config):
            job = {**target, "id": str(uuid4()), "action": "edit_pick_rules",
                   "expires": int(time.time()) + 50, "parameters": params, "_local_session": claim}
            self.plugin.pending.put((settings, target, job))
            self.plugin.handle_command()
            self.assertEqual(worker.call_args.kwargs["kwargs"]["expected_credential"], scope[-1])
            return worker.call_args.kwargs["args"][-1]

        with patch.object(self.plugin.phBot, "get_config_path", create=True, return_value=str(profile)), \
             patch.object(self.plugin, "post"), patch.object(self.plugin.time, "monotonic", return_value=20), \
             patch.object(self.plugin.threading, "Thread") as worker:
            profile.write_text(json.dumps({"Shared Pick Filter": False}))
            initial = report()
            self.assertTrue(initial["pick_rules_edit"])
            self.assertTrue(initial["pick_rules_bulk_edit"])
            params = {"profile": "Hunt", "expected_revision": initial["pick_rules_revision"],
                      "item_ids": [18, 22], "changes": {"pick": False, "sell": True, "store_guild": True,
                      "drop": True, "take_storage": True, "take_guild": False,
                      "take_quantity": 100_000, "pick_quantity": 0}}
            paused = {**config, "pick_rule_access": [{**target, "mode": "read_only"}]}
            self.plugin.CONFIG.write_text(json.dumps(paused))
            read_only = report(paused)
            self.assertEqual(read_only["pick_rules_revision"], initial["pick_rules_revision"])
            self.assertNotIn("pick_rules_edit", read_only)
            self.assertFalse(dispatch(params))
            self.assertFalse(dispatch(params, settings=paused))
            self.plugin.CONFIG.write_text(json.dumps(config))
            for update in ({"profile": "Other"}, {"expected_revision": "0" * 64}, {"item_ids": [18, 18]},
                           {"item_ids": [18, 31]}, {"item_ids": [18, 99]}, {"item_ids": [True]},
                           {"changes": {"sound": True}}, {"changes": {"pick": 0}}, {"changes": {"drop": 1}},
                           {"changes": {"pick_quantity": -1}}, {"changes": {"take_quantity": 100_001}},
                           {"changes": {"take_quantity": 1.5}}, {"changes": {"take_quantity": True}},
                           {"changes": {"take_quantity": 50}, "item_ids": [18, 31]}):
                self.assertFalse(dispatch({**params, **update}))
            self.assertFalse(dispatch(params, (scope, session[1] + 1)))

            profile.write_text(json.dumps({"Shared Pick Filter": True}))
            shared = report()
            self.assertNotIn("pick_rules_edit", shared)
            self.assertNotIn("pick_rules_bulk_edit", shared)
            self.assertFalse(dispatch(params))
            profile.write_text(json.dumps({"Shared Pick Filter": False}))

            connection.execute("BEGIN IMMEDIATE")
            try:
                self.assertFalse(dispatch(params))
            finally:
                connection.rollback()
            self.assertEqual(connection.execute("SELECT id,pick,sell FROM pickfilter ORDER BY id").fetchall(),
                             [(18, 1, 0), (22, 0, 0), (31, 1, None)])
            connection.execute("UPDATE pickfilter SET quantity=200000 WHERE id=18")
            connection.commit()
            self.assertFalse(dispatch(params))
            connection.execute("UPDATE pickfilter SET quantity=150000 WHERE id=18")
            connection.commit()
            self.assertTrue(dispatch(params))
            self.assertEqual(connection.execute(
                "SELECT id,pick,pet,sell,store,storeguild,sound,drop_item,takestorage,takeguildstorage,take_quantity,quantity"
                " FROM pickfilter ORDER BY id"
            ).fetchall(), [(18, 0, 0, 1, 1, 1, "private path", 1, 1, 0, 100_000, 0),
                           (22, 0, 1, 1, 0, 1, "", 1, 1, 0, 100_000, 0),
                           (31, 1, 0, None, 1, 0, None, None, None, 0, None, 2)])
            self.assertEqual(connection.execute("SELECT message FROM chat").fetchone(), ("private chat fixture",))
            self.assertFalse(dispatch(params))
            updated = report()
            self.assertTrue(updated["pick_rules_edit"])
            self.assertNotEqual(updated["pick_rules_revision"], initial["pick_rules_revision"])
            self.assertFalse(dispatch({**params, "expected_revision": updated["pick_rules_revision"]}))

    def test_pick_sound_assignment_keeps_paths_local_and_rechecks_saved_values_and_wav_contents(self):
        import wave

        database = self.root / "Legion_Blade.db3"
        profile = self.root / "Legion_Blade.Hunt.json"
        profile.write_text(json.dumps({"Shared Pick Filter": False}))
        audio = self.root / "private pickup.wav"
        invalid = self.root / "invalid.wav"
        invalid.write_bytes(b"not a WAV")

        def write_audio(samples):
            with wave.open(str(audio), "wb") as wav:
                wav.setparams((1, 1, 8000, 0, "NONE", "not compressed"))
                wav.writeframes(samples)

        write_audio(b"\x80\x81")
        connection = sqlite3.connect(database)
        self.addCleanup(connection.close)
        connection.executescript("""
            CREATE TABLE pickfilter(id INTEGER PRIMARY KEY, name TEXT, type TEXT, level INTEGER,
                tid1 INTEGER, tid2 INTEGER, tid3 INTEGER, rare BOOLEAN, pick BOOLEAN, pet BOOLEAN,
                sell BOOLEAN, store BOOLEAN, storeguild BOOLEAN, sound TEXT);
            INSERT INTO pickfilter(id,pick,sound) VALUES
                (18,0,'private original.wav'),(22,1,''),(30,1,NULL);
        """)
        target = {"server": "Legion", "name": "Blade"}
        config = {**self.config, "pick_rule_characters": [target],
                  "command_characters": [{**target, "settings": ["pick_rules"], "pick_rule_sound_files": {
                      "Rare pickup": audio.name, "Invalid": invalid.name, "Missing": "missing.wav",
                  }}]}
        me = self.plugin.get_character_data()
        self.plugin.get_profile.return_value = "Hunt"
        scope = self.plugin.event_scope(config, me["server"], me["name"], me["account_id"])
        self.plugin.active_game_frame = (scope, int(time.time()))
        session = self.plugin.game_session_id(self.plugin.game_epoch)
        revision = self.plugin.character_rules_revision(session, "pick-rules", self.plugin.read_pick_rules("Legion", "Blade"))
        [(choice_id, label, path)] = self.plugin.local_pick_sounds(config, me, session, "Hunt")
        self.assertEqual((label, path), ("Rare pickup", audio.resolve()))
        self.assertNotEqual(next(self.plugin.local_pick_sounds(config, me, session, "Other"))[0], choice_id)
        params = {"profile": "Hunt", "expected_revision": revision, "item_ids": [18, 22],
                  "changes": {"pick": True}, "sound": {"kind": "assign", "id": choice_id}}

        def dispatch(changes):
            return self.plugin.change_pick_rules(config, me, {"parameters": changes,
                "_local_session": (scope, self.plugin.game_epoch)})

        with patch.object(self.plugin.phBot, "get_config_path", create=True, return_value=str(profile)), \
             patch.object(self.plugin, "post") as post:
            data = self.plugin.collect(me)
            data["bot_controls"] = True
            self.plugin.publish(config, data, {}, protection=(str(profile), profile.name))
            self.assertTrue(data["pick_rules_sound_edit"])
            self.assertNotIn("sound_catalog", data)
            frame = next(call.args[1] for call in post.call_args_list if len(call.args) >= 3 and call.args[2] == "pick-rules")
            self.assertEqual(frame["sound_catalog"], {"profile":"Hunt", "choices":[{"id":choice_id, "label":label}]})
            self.assertNotIn(audio.name, json.dumps(frame))
            self.assertNotIn("private original.wav", json.dumps(frame))
            self.assertIs(frame["rows"][1]["has_sound"], False)
            self.assertFalse(dispatch({**params, "sound": {"kind": "assign", "id": choice_id, "path": str(audio)}}))
            self.assertFalse(dispatch({**params, "item_ids": [18, 30]}))
            connection.execute("UPDATE pickfilter SET sound='private changed.wav' WHERE id=18")
            connection.commit()
            self.assertFalse(dispatch(params))
            connection.execute("UPDATE pickfilter SET sound='private original.wav' WHERE id=18")
            connection.commit()
            write_audio(b"\x80\x80")
            self.assertFalse(dispatch(params))
            write_audio(b"\x80\x81")
            self.assertTrue(dispatch(params))
            self.assertEqual(connection.execute("SELECT id,pick,sound FROM pickfilter ORDER BY id").fetchall(),
                             [(18, 1, str(path)), (22, 1, str(path)), (30, 1, None)])
            after = self.plugin.character_rules_revision(session, "pick-rules", self.plugin.read_pick_rules("Legion", "Blade"))
            clear = {"profile":"Hunt", "expected_revision":after, "item_ids":[18], "sound":{"kind":"clear"}}
            self.assertTrue(dispatch(clear))
            self.assertEqual(connection.execute("SELECT id,pick,sound FROM pickfilter ORDER BY id").fetchall(),
                             [(18, 1, ""), (22, 1, str(path)), (30, 1, None)])

    def test_ez_pick_rules_apply_all_matched_rows_and_keep_other_rules_and_columns(self):
        classify = self.plugin.pick_rule_ez_group
        self.assertEqual(classify(3, 11, 3, "ITEM_MALL_DSTAB_HP"), "tablets")
        self.assertIsNone(classify(3, 11, 3, "ITEM_ETC_ARCHEMY_RECIPE_KEY"))
        self.assertEqual(classify(3, 11, 5, "ITEM_ETC_UPGRADE_JOB_ELITE_ELEMENT_1"), "elements")
        self.assertIsNone(classify(3, 11, 5, "ITEM_MALL_DSTAB_ELEMENT_1"))
        database = self.root / "Legion_Blade.db3"
        session = self.plugin.game_session_id(self.plugin.game_epoch)
        with sqlite3.connect(database) as connection:
            connection.executescript("""
                CREATE TABLE pickfilter(id INTEGER PRIMARY KEY, name TEXT, type TEXT, level INTEGER,
                    tid1 INTEGER, tid2 INTEGER, tid3 INTEGER, rare BOOLEAN, pick BOOLEAN, pet BOOLEAN,
                    sell BOOLEAN, store BOOLEAN, storeguild BOOLEAN, sound TEXT);
                ALTER TABLE pickfilter ADD COLUMN drop_item BOOLEAN;
                ALTER TABLE pickfilter ADD COLUMN quantity INTEGER;
                INSERT INTO pickfilter(id,type,tid1,tid2,tid3,pick,pet,sell,store,storeguild,sound) VALUES
                    (110,'ITEM_ETC_HP_POTION_03',3,1,1,0,1,1,1,0,'local'),
                    (111,'ITEM_QNO_HP_FIXTURE',3,1,1,0,1,1,1,0,NULL),
                    (112,'ITEM_QNO_DELIVERY',3,9,0,0,1,1,1,1,NULL),
                    (113,'ITEM_ETC_ARCHEMY_MATERIAL_FIXTURE',3,11,4,0,0,0,NULL,0,NULL);
                UPDATE pickfilter SET drop_item=1,quantity=50 WHERE id=110;
            """)
            connection.executemany(
                "INSERT INTO pickfilter(id,tid1,tid2,tid3,pick,pet,sell,store,storeguild) VALUES (?,1,11,3,1,0,0,1,0)",
                [(item,) for item in range(1, 106)],
            )
        def rules():
            return self.plugin.read_pick_rules("Legion", "Blade")
        initial = rules()
        self.assertEqual([row.get("ez_group") for row in initial[-4:]], ["hp", None, "quest", "materials"])
        revision = self.plugin.character_rules_revision(session, "pick-rules", initial)
        changes = {"profile": "Hunt", "expected_revision": revision,
                   "groups": {"armor": ["sell"], "hp": ["pick"], "quest": ["pet_pick"]}}
        for invalid in ({"materials": ["pick"]}, {"quest": ["store"]}, {"armor": ["sell", "sell"]}, {"armor": []},
                        {"elements": ["pet_pick"]}, {"fixture": ["pick"]}, {"hp": ["pick"], "materials": ["pick"]}):
            self.assertFalse(self.plugin.save_pick_rules(database, session, {**changes, "groups": invalid}))
            self.assertEqual(rules(), initial)
        self.assertTrue(self.plugin.save_pick_rules(database, session, changes))
        self.assertFalse(self.plugin.save_pick_rules(database, session, changes))
        with sqlite3.connect(database) as connection:
            rows = connection.execute("SELECT id,pick,pet,sell,store,storeguild,sound FROM pickfilter ORDER BY id").fetchall()
            self.assertEqual(connection.execute("SELECT drop_item,quantity FROM pickfilter WHERE id=110").fetchone(), (1, 50))
        self.assertEqual(rows[:105], [(item, 0, 0, 1, 0, 0, None) for item in range(1, 106)])
        self.assertEqual(rows[-4:], [(110, 1, 0, 0, 0, 0, "local"), (111, 0, 1, 1, 1, 0, None),
                                     (112, 0, 1, 0, 1, 1, None), (113, 0, 0, 0, None, 0, None)])
        current = self.plugin.character_rules_revision(session, "pick-rules", rules())
        self.assertFalse(self.plugin.save_pick_rules(database, session, {**changes, "expected_revision": current}))
        bulk = {"profile": "Hunt", "expected_revision": current, "item_ids": list(range(1, 106)),
                "changes": {"drop": True}}
        self.assertFalse(self.plugin.save_pick_rules(database, session, bulk))
        bulk["changes"] = {"store": True}
        self.assertTrue(self.plugin.save_pick_rules(database, session, bulk))
        with sqlite3.connect(database) as connection:
            saved = connection.execute("SELECT id,store FROM pickfilter WHERE id<=110 ORDER BY id").fetchall()
        self.assertEqual(saved, [(item, 1) for item in range(1, 106)] + [(110, 0)])

    def test_quest_walk_script_choices_and_assignment_use_local_validated_files(self):
        source = self.root / "Legion_Blade.db3"
        with sqlite3.connect(source) as db:
            db.executescript("CREATE TABLE quest(id INTEGER PRIMARY KEY, quest_servername TEXT, enabled BOOLEAN,"
                             "return_scroll BOOLEAN, script TEXT); INSERT INTO quest VALUES(0,'Q_ZERO',0,1,'');")
        scripts = self.root / "Native quest walks"
        scripts.mkdir()
        route = scripts / "fixture-quest.txt"
        route.write_text("walk,10,20,0\nquest,Çoban,Quest from phBot,safe\n", encoding="utf-8")
        other = scripts / "unknown.txt"
        other.write_text("walk,10,20,0\nDoScript\n", encoding="utf-8")
        me = self.plugin.get_character_data()
        config = {**self.config, "quest_rule_characters": [{"server": "Legion", "name": "Blade"}],
                  "command_characters": [{"server": "Legion", "name": "Blade", "settings": ["quest_rules"],
                                          "quest_script_directories": {"Quest return": scripts.name}}]}
        session = self.plugin.game_session_id(self.plugin.game_epoch)
        choices = list(self.plugin.local_quest_scripts(config, me, session, "Hunt"))
        self.assertEqual(len(choices), 1)
        token, label, path = choices[0]
        self.assertEqual((label, path), ("Quest return / fixture-quest", route.resolve()))
        self.assertNotEqual(token, list(self.plugin.local_quest_scripts(config, me, session, "Camp"))[0][0])
        self.assertIsNone(self.plugin.read_local_training_script(str(route)))
        rules = self.plugin.read_quest_rules("Legion", "Blade")
        params = {"profile": "Hunt", "catalog_revision": "a" * 64, "quests": [{"id": 0, "code": "Q_ZERO"}],
                  "expected_revision": self.plugin.character_rules_revision(session, "quest-rules", rules), "changes": {},
                  "script": {"kind": "local", "id": token}}
        self.plugin.get_profile.return_value = "Hunt"
        with patch.object(self.plugin, "same_game_session", return_value=True), \
             patch.object(self.plugin.phBot, "get_config_path", create=True), \
             patch.object(self.plugin, "read_quest_catalog", return_value=("a" * 64, [])):
            self.assertTrue(self.plugin.change_quest_rules(config, me, {"parameters": params}))
            rules = self.plugin.read_quest_rules("Legion", "Blade")
            self.assertTrue(rules[0]["has_script"])
            self.assertNotIn(str(route), json.dumps(rules))
            with sqlite3.connect(source) as db:
                self.assertEqual(db.execute("SELECT enabled,return_scroll,script FROM quest").fetchone(), (0, 1, str(route)))
            params["expected_revision"] = self.plugin.character_rules_revision(session, "quest-rules", rules)
            route.write_text("walk,21,20,0\nquest,Çoban,Quest from phBot,safe\n", encoding="utf-8")
            self.assertFalse(self.plugin.change_quest_rules(config, me, {"parameters": params}))
            params["script"] = {"kind": "clear"}
            self.assertTrue(self.plugin.change_quest_rules(config, me, {"parameters": params}))
        with sqlite3.connect(source) as db:
            self.assertEqual(db.execute("SELECT script FROM quest").fetchone(), ("",))
        self.assertTrue(route.exists())

    def test_quest_rule_edits_bind_ids_and_codes_and_preserve_native_scripts(self):
        source = self.root / "Legion_Blade.db3"
        with sqlite3.connect(source) as db:
            db.executescript("""CREATE TABLE quest(id INTEGER PRIMARY KEY, quest_servername TEXT, enabled BOOLEAN,
                return_scroll BOOLEAN, script TEXT);
                INSERT INTO quest VALUES (0,'Q_ZERO',0,0,'local-only-fixture'),(7,'Q_SEVEN',0,1,''),
                    (9,'Q_NINE',NULL,0,''),(22,'Q_OTHER',0,0,'');
                CREATE TABLE unrelated(value TEXT);
                INSERT INTO unrelated VALUES ('preserved');""")
        rows = self.plugin.read_quest_rules("Legion", "Blade")
        self.assertEqual(rows[0], {"id": 0, "code": "Q_ZERO", "enabled": False, "return_scroll": False, "has_script": True})
        self.assertIsNone(rows[2]["enabled"])
        self.assertNotIn("local-only-fixture", json.dumps(rows))
        session = self.plugin.game_session_id(self.plugin.game_epoch)
        revision = self.plugin.character_rules_revision(session, "quest-rules", rows)
        params = {"quests": [{"id": 0, "code": "Q_ZERO"}, {"id": 7, "code": "Q_SEVEN"}],
                  "expected_revision": revision, "changes": {"enabled": True, "return_scroll": True}}
        for invalid in ({"quests": [{"id": 0, "code": "Q_WRONG"}]},
                        {"quests": [params["quests"][0]] * 2},
                        {"quests": [*params["quests"], {"id": 9, "code": "Q_NINE"}]},
                        {"changes": {"script": True}}, {"changes": {"enabled": 1}}):
            self.assertFalse(self.plugin.save_quest_rules(source, session, {**params, **invalid}))
        self.assertEqual(self.plugin.read_quest_rules("Legion", "Blade"), rows)
        self.assertTrue(self.plugin.save_quest_rules(source, session, params))
        self.assertFalse(self.plugin.save_quest_rules(source, session, params))
        with sqlite3.connect(source) as db:
            self.assertEqual(db.execute("SELECT id,enabled,return_scroll,script FROM quest ORDER BY id").fetchall(), [
                (0, 1, 1, "local-only-fixture"), (7, 1, 1, ""), (9, None, 0, ""), (22, 0, 0, ""),
            ])
            self.assertEqual(db.execute("SELECT value FROM unrelated").fetchone(), ("preserved",))

    def test_compact_quest_edit_matches_the_full_native_catalog_before_saving(self):
        source = self.root / "Legion_Blade.db3"
        catalog = [{"id": index, "code": f"Q_NATIVE_{index}"} for index in range(751)]
        with sqlite3.connect(source) as db:
            db.execute("""CREATE TABLE quest(id INTEGER PRIMARY KEY, quest_servername TEXT,
                enabled BOOLEAN, return_scroll BOOLEAN, script TEXT)""")
            db.executemany("INSERT INTO quest VALUES(?,?,0,0,'')", [(row["id"], row["code"]) for row in catalog])
        me = self.plugin.get_character_data()
        target = {"server": "Legion", "name": "Blade"}
        config = {**self.config, "quest_rule_characters": [target],
                  "command_characters": [{**target, "settings": ["quest_rules"]}]}
        session = self.plugin.game_session_id(self.plugin.game_epoch)
        rows = self.plugin.read_quest_rules("Legion", "Blade")
        params = {"profile": "Hunt", "catalog_revision": "a" * 64, "quest_ids": list(range(751)),
                  "expected_revision": self.plugin.character_rules_revision(session, "quest-rules", rows),
                  "changes": {"enabled": True}}
        self.plugin.get_profile.return_value = "Hunt"

        def change(overrides):
            return self.plugin.change_quest_rules(config, me, {"parameters": {**params, **overrides}})

        with patch.object(self.plugin, "same_game_session", return_value=True), \
             patch.object(self.plugin.phBot, "get_config_path", create=True), \
             patch.object(self.plugin, "read_quest_catalog", return_value=("a" * 64, catalog)):
            self.assertFalse(change({"catalog_revision": "b" * 64}))
            self.assertFalse(change({"quest_ids": [751]}))
            self.assertFalse(change({"quest_ids": [0, 0]}))
            self.assertFalse(change({"quests": []}))
            original = catalog[-1]["code"]
            catalog[-1]["code"] = "Q_WRONG"
            self.assertFalse(change({}))
            self.assertEqual(self.plugin.read_quest_rules("Legion", "Blade"), rows)
            catalog[-1]["code"] = original
            self.assertTrue(change({}))
            self.assertFalse(change({}))
        with sqlite3.connect(source) as db:
            self.assertEqual(db.execute("SELECT count(*) FROM quest WHERE enabled=1 AND return_scroll=0 AND script=''")
                             .fetchone(), (751,))

    def test_trade_items_use_the_character_table_and_save_a_revision_checked_selection(self):
        database = self.root / "Legion_Blade.db3"
        with sqlite3.connect(database) as db:
            db.executescript("""CREATE TABLE trade(id INTEGER PRIMARY KEY, servername TEXT, name TEXT,
                enabled BOOLEAN, quantity INTEGER); INSERT INTO trade VALUES
                (16,'ITEM_A','Test silk',0,0),(27,'ITEM_B','Test pottery',1,21),(32,NULL,'Unknown item',0,0);
                CREATE TABLE unrelated(value TEXT); INSERT INTO unrelated VALUES('untouched');""")
        target = {"server": "Legion", "name": "Blade"}
        config = {**self.config, "trade_item_characters": [target],
                  "command_characters": [{**target, "settings": ["trade_items"]}]}
        me = self.plugin.get_character_data()
        scope = self.plugin.event_scope(config, "Legion", "Blade", me["account_id"])
        report = {**target, "game_session": self.plugin.game_session_id(self.plugin.game_epoch),
                  "bot_controls": True, "profile": "Hunt"}
        with patch.object(self.plugin.phBot, "get_config_path", create=True), \
             patch.object(self.plugin, "post") as send:
            self.plugin.trade_items.observe(config, report, scope, None)
            self.plugin.trade_items.send(config, target, scope[-1])
            payload = send.call_args.args[1]
            self.assertEqual(send.call_args.args[2], "trade-items")
            self.assertTrue(report["trade_items_edit"])
        self.assertEqual(payload["items"][0], {"id": 16, "name": "Test silk", "code": "ITEM_A", "enabled": False, "quantity": 0})
        revision = payload["revision"]
        params = {"expected_revision": revision, "item_ids": [16, 27], "changes": {"enabled": True, "quantity": 21}}

        def change(overrides):
            return self.plugin.change_trade_items(config, me, {"parameters": {**params, **overrides}})

        with patch.object(self.plugin.phBot, "get_config_path", create=True), patch.object(self.plugin, "same_game_session", return_value=True):
            self.assertFalse(change({"item_ids": [16, 32]}))
            self.assertFalse(change({"item_ids": [16, 16]}))
            self.assertFalse(change({"changes": {"quantity": 2**31}}))
            with sqlite3.connect(database) as db:
                db.execute("UPDATE trade SET servername='ITEM_REPLACED' WHERE id=27")
            self.assertFalse(change({}))
            with sqlite3.connect(database) as db:
                self.assertEqual(db.execute("SELECT enabled,quantity FROM trade WHERE id=16").fetchone(), (0, 0))
                db.execute("UPDATE trade SET servername='ITEM_B' WHERE id=27")
            self.assertTrue(change({}))
            self.assertFalse(change({}))
        with sqlite3.connect(database) as db:
            self.assertEqual(db.execute("SELECT id,enabled,quantity FROM trade ORDER BY id").fetchall(),
                             [(16, 1, 21), (27, 1, 21), (32, 0, 0)])
            self.assertEqual(db.execute("SELECT value FROM unrelated").fetchone(), ("untouched",))

    def test_stall_rules_keep_native_identifiers_nullable_fields_and_exact_prices(self):
        database = self.root / "Legion_Blade.db3"
        with sqlite3.connect(database) as db:
            db.executescript("""CREATE TABLE stall(id INTEGER PRIMARY KEY, servername TEXT, name TEXT, level INTEGER,
                stall BOOLEAN, stall_price INTEGER, consignment BOOLEAN, consignment_price INTEGER,
                quantity INTEGER, rare BOOLEAN);
                INSERT INTO stall VALUES
                    (16,'ITEM_A','Fixture item',11,1,9223372036854775807,0,0,0,1),
                    (27,'ITEM_B','',0,2,-1,1,9007199254740993,1,0);
                CREATE TABLE pickfilter(id INTEGER PRIMARY KEY, type TEXT, tid1 INTEGER, tid2 INTEGER, tid3 INTEGER);
                INSERT INTO pickfilter VALUES (16,'ITEM_A',3,5,0),(27,'ITEM_b',1,6,1);""")
        target = {"server": "Legion", "name": "Blade"}
        me = self.plugin.get_character_data()
        config = {**self.config, "stall_rule_characters": [target]}
        scope = self.plugin.event_scope(config, "Legion", "Blade", me["account_id"])
        report = {**target, "bot_controls": True, "profile": "Hunt",
                  "game_session": self.plugin.game_session_id(self.plugin.game_epoch)}
        with patch.object(self.plugin, "post") as send:
            self.plugin.stall_rules.observe(config, report, scope, None)
            self.plugin.stall_rules.send(config, target, scope[-1])
            self.assertEqual(send.call_args.args[2], "stall-rules")
            payload = send.call_args.args[1]
        self.assertEqual(payload["revision"], report["stall_rules_revision"])
        self.assertNotIn("stall_rules_edit", report)
        self.assertEqual(payload["rows"], [
            {"id": 16, "code": "ITEM_A", "name": "Fixture item", "level": 11, "rare": True,
             "type_ids": [3, 5, 0], "stall": True, "stall_price": "9223372036854775807",
             "consignment": False, "consignment_price": "0", "quantity": 0},
            {"id": 27, "code": "ITEM_B", "name": None, "level": 0, "rare": False,
             "type_ids": None, "stall": None, "stall_price": None,
             "consignment": True, "consignment_price": "9007199254740993", "quantity": 1},
        ])
        with sqlite3.connect(database) as db:
            db.execute("DROP TABLE pickfilter")
        self.assertIsNone(self.plugin.read_stall_rules("Legion", "Blade")[0]["type_ids"])
        self.plugin.stall_rules.observe({**self.config, "stall_rule_characters": []}, report, scope, None)
        self.assertNotIn("stall_rules_revision", report)

    def test_stall_filter_writes_confirm_native_values_and_roll_back_a_failed_bulk_edit(self):
        database = self.root / "Legion_Blade.db3"
        with sqlite3.connect(database) as db:
            db.executescript("""CREATE TABLE stall(id INTEGER PRIMARY KEY, servername TEXT COLLATE NOCASE,
                name TEXT, level INTEGER, stall BOOLEAN, stall_price INTEGER, consignment BOOLEAN,
                consignment_price INTEGER, quantity INTEGER, rare BOOLEAN, CHECK(id<>27 OR quantity<>99));
                INSERT INTO stall VALUES (16,'ITEM_A','Fixture normal item',11,0,0,0,0,1,0),
                    (27,'ITEM_B','Fixture rare item',12,0,12,0,20,1,1),
                    (29,'ITEM_C',NULL,1,0,0,0,0,1,0);
                CREATE TABLE unrelated(note TEXT); INSERT INTO unrelated VALUES('keep');""")
        target = {"server": "Legion", "name": "Blade"}
        me = self.plugin.get_character_data()
        self.plugin.get_profile.return_value = "Hunt"
        config = {**self.config, "stall_rule_characters": [target],
                  "command_characters": [{**target, "settings": ["stall_rules"]}]}
        scope = self.plugin.event_scope(config, "Legion", "Blade", me["account_id"])
        report = {**target, "bot_controls": True, "profile": "Hunt",
                  "game_session": self.plugin.game_session_id(self.plugin.game_epoch)}

        def change(params):
            return self.plugin.change_stall_rules(config, me, {"parameters": params})

        with patch.object(self.plugin.phBot, "get_config_path", create=True), \
             patch.object(self.plugin, "same_game_session", return_value=True):
            self.plugin.stall_rules.observe(config, report, scope, None)
            self.assertTrue(report["stall_rules_edit"])
            params = {"expected_revision": report["stall_rules_revision"], "item_ids": [16, 27],
                      "changes": {"stall": True, "stall_price": "9223372036854775807", "consignment": True,
                                  "consignment_price": "9007199254740993", "quantity": 0}}
            for bad in ({"item_ids": [16, 16]}, {"changes": {"rare": False}}, {"changes": {"stall": 1}},
                        {"changes": {"stall_price": "00"}}, {"changes": {"consignment_price": 1}},
                        {"changes": {"stall_price": "9223372036854775808"}}, {"changes": {"quantity": 2**31}}):
                self.assertFalse(change({**params, **bad}))
            with self.assertRaises(sqlite3.IntegrityError):
                change({**params, "changes": {"quantity": 99}})
            with sqlite3.connect(database) as db:
                self.assertEqual(db.execute("SELECT quantity FROM stall WHERE id=16").fetchone(), (1,))
                db.execute("UPDATE stall SET servername='ITEM_b' WHERE id=27")
            self.assertFalse(change(params))
            with sqlite3.connect(database) as db:
                db.execute("UPDATE stall SET servername='ITEM_B' WHERE id=27")
                db.execute("CREATE TRIGGER stall_unsupported AFTER UPDATE ON stall BEGIN SELECT 1; END")
            self.assertFalse(change(params))
            with sqlite3.connect(database) as db:
                db.execute("DROP TRIGGER stall_unsupported")
            self.assertTrue(change(params))
            self.assertFalse(change(params))
            self.assertTrue(self.plugin.stall_rules.dirty.is_set())
        with sqlite3.connect(database) as db:
            fields = "id,stall,stall_price,consignment,consignment_price,quantity,rare"
            self.assertEqual(db.execute(f"SELECT {fields} FROM stall ORDER BY id").fetchall(), [
                (16, 1, 9223372036854775807, 1, 9007199254740993, 0, 0),
                (27, 1, 9223372036854775807, 1, 9007199254740993, 0, 1),
                (29, 0, 0, 0, 0, 1, 0),
            ])
            self.assertEqual(db.execute("SELECT note FROM unrelated").fetchone(), ("keep",))

    def test_town_buy_catalog_and_save_keep_other_items_and_tables_unchanged(self):
        from uuid import uuid4

        database = self.root / "Legion_Blade.db3"
        connection = sqlite3.connect(database)
        self.addCleanup(connection.close)
        connection.executescript("""
            CREATE TABLE town(id INTEGER PRIMARY KEY, item_servername TEXT, item_name TEXT,
                enabled BOOLEAN, quantity INTEGER, from_level INTEGER, buy_once BOOLEAN, local_note TEXT);
            CREATE TABLE pickfilter(id INTEGER PRIMARY KEY, type TEXT, level INTEGER);
            CREATE TABLE chat(message TEXT);
            INSERT INTO town VALUES
                (11,'ITEM_MP_HIGH','Recovery potion',0,0,1,0,'private rule note'),
                (12,'ITEM_HP_HIGH','Recovery potion',1,30,0,1,NULL),
                (30,'ITEM_UNNAMED',NULL,0,1,0,NULL,NULL);
            INSERT INTO pickfilter VALUES(11,'ITEM_MP_HIGH',80),(12,'ITEM_WRONG',81);
            INSERT INTO chat VALUES('private contents');
        """)
        target = {"server": "Legion", "name": "Blade"}
        config = {**self.config, "town_buy_characters": [target],
                  "command_characters": [{**target, "settings": ["town_buy"]}]}
        self.plugin.CONFIG.write_text(json.dumps(config))
        me = self.plugin.get_character_data()
        self.plugin.get_profile.return_value = "Hunt"
        scope = self.plugin.event_scope(config, "Legion", "Blade", me["account_id"])
        self.plugin.active_game_frame = (scope, int(time.time()))

        def report(publisher=config):
            data = self.plugin.collect(me)
            data["bot_controls"] = True
            post.reset_mock()
            self.plugin.publish(publisher, data, {})
            frames = [call.args[1] for call in post.call_args_list if len(call.args) >= 3 and call.args[2] == "town-buy"]
            return data, frames

        def dispatch(params, epoch=None):
            command = {**target, "action": "edit_town_buy", "id": str(uuid4()), "expires": int(time.time()) + 50,
                       "_local_session": (scope, self.plugin.game_epoch if epoch is None else epoch),
                       "parameters": params}
            self.plugin.pending.put((config, target, command))
            self.plugin.handle_command()
            self.assertEqual(worker.call_args.kwargs["kwargs"]["expected_credential"], scope[-1])
            return worker.call_args.kwargs["args"][-1]

        with patch.object(self.plugin.phBot, "get_config_path", create=True), \
             patch.object(self.plugin, "post") as post, patch.object(self.plugin.time, "monotonic", return_value=20), \
             patch.object(self.plugin.threading, "Thread") as worker:
            data, frames = report({**self.config, "town_buy_characters": []})
            self.assertNotIn("town_buy_revision", data)
            self.assertEqual(frames, [])
            data, frames = report(self.config)
            self.assertTrue(data["town_buy_edit"])
            first_revision = data["town_buy_revision"]
            items = frames[0]["items"]
            self.assertEqual(items, [
                {"id": 11, "code": "ITEM_MP_HIGH", "name": "Recovery potion", "level": 80,
                 "enabled": False, "quantity": 0, "from_level": 1, "buy_once": False},
                {"id": 12, "code": "ITEM_HP_HIGH", "name": "Recovery potion", "level": None,
                 "enabled": True, "quantity": 30, "from_level": 0, "buy_once": True},
                {"id": 30, "code": "ITEM_UNNAMED", "name": None, "level": None,
                 "enabled": False, "quantity": 1, "from_level": 0, "buy_once": None},
            ])
            self.assertNotIn("private", json.dumps(frames))
            params = {"expected_revision": first_revision, "item_id": 11,
                      "changes": {"enabled": True, "quantity": 100000, "from_level": 0, "buy_once": True}}
            self.assertFalse(dispatch(params, epoch=self.plugin.game_epoch + 1))
            for update in ({"item_id": True}, {"item_id": 200}, {"item_id": 30},
                           {"changes": {"quantity": 100001}}, {"changes": {"quantity": True}},
                           {"changes": {"enabled": 1}}, {"changes": {"from_level": -1}},
                           {"changes": {"local_note": "break"}}, {"expected_revision": "0" * 64}):
                self.assertFalse(dispatch({**params, **update}))
            connection.execute("UPDATE town SET quantity=5 WHERE id=12")
            connection.commit()
            self.assertFalse(dispatch(params))  # Another native edit changed the catalog.
            connection.execute("UPDATE town SET quantity=30 WHERE id=12")
            connection.commit()
            self.assertTrue(dispatch(params))
            self.assertEqual(connection.execute("SELECT id,enabled,quantity,from_level,buy_once,local_note FROM town ORDER BY id")
                             .fetchall(), [(11, 1, 100000, 0, 1, "private rule note"), (12, 1, 30, 0, 1, None),
                                           (30, 0, 1, 0, None, None)])
            self.assertEqual(connection.execute("SELECT message FROM chat").fetchone(), ("private contents",))
            self.assertEqual(connection.execute("SELECT * FROM pickfilter ORDER BY id").fetchall(),
                             [(11, "ITEM_MP_HIGH", 80), (12, "ITEM_WRONG", 81)])
            data, frames = report()
            self.assertNotEqual(data["town_buy_revision"], first_revision)
            self.assertEqual(frames[0]["items"][0]["quantity"], 100000)
            self.assertFalse(dispatch({**params, "expected_revision": data["town_buy_revision"]}))

    def test_party_buff_aliases_use_verified_native_rank_families_and_locale(self):
        skills = {
            1: {"name": "Force fixture", "mastery": 518, "level": 52, "servername": "SKILL_EU_CLERIC_BLESSA_STR_A_08"},
            2: {"name": "Mind fixture", "mastery": 518, "level": 118, "servername": "SKILL_EU_CLERIC_BLESSA_INT_B_09"},
            3: {"name": "Armor fixture", "mastery": 518, "level": 122, "servername": "SKILL_EU_CLERIC_BLESSA_PHYSICAL_C_01"},
            4: {"name": "Ward fixture", "mastery": 518, "level": 120, "servername": "SKILL_EU_CLERIC_BLESSA_MAGICAL_B_06"},
            5: {"name": "Wrong family", "mastery": 518, "level": 120, "servername": "SKILL_EU_CLERIC_BLESSA_STR_E_01"},
            6: {"name": "Wrong mastery", "mastery": 517, "level": 120, "servername": "SKILL_EU_CLERIC_BLESSA_STR_B_01"},
            7: {"name": "Nightmare fixture", "mastery": 516, "level": 120, "servername": "SKILL_EU_WARLOCK_SOULA_STUNLINK_B_01"},
            8: {"name": "Scream Mask fixture", "mastery": 516, "level": 114, "servername": "SKILL_EU_WARLOCK_SOULA_STUNLINK_A_10"},
        }
        with patch.object(self.plugin.phBot, "get_locale", return_value=None, create=True):
            frame = self.plugin.mastery_observation({}, {"server": "Legion", "locale": self.plugin.VSRO}, {}, skills)
            outside = self.plugin.mastery_observation({}, {"server": "Other", "locale": 1}, {}, skills)
        self.assertEqual({row["id"]: row["party_buff_key"] for row in frame["skills"] if "party_buff_key" in row},
                         {1: "Str", 2: "Int", 3: "Physical Buff", 4: "Magical Buff", 7: "Mask of Nightmare"})
        self.assertTrue(all("party_buff_key" not in row for row in outside["skills"]))

    def test_party_buff_edits_preserve_other_native_recipients_and_require_the_current_map(self):
        field = "skills.Party Buffs"
        native = {"Str": ["Legacy ", "Legacy "], "Int": ["Cleric"], "Native future key": []}
        saved = {"Skills": {"Party Buffs": native, "Protection": False}, "Lure": {"Local path": "fixture"}}
        observed = self.plugin.attack_fields(saved)
        self.assertEqual(observed, {field: native})
        session = self.plugin.game_session_id(self.plugin.game_epoch)
        revision = self.plugin.attack_revision(session, "Hunt", observed)
        changes = {"Str": ["Cleric", "Legacy "], "Native future key": ["Bard"]}

        def prepare(rows, profile=saved):
            return self.plugin.prepare_profile_edit(self.config, {}, {
                "action": "set_attack",
                "parameters": {"profile": "Hunt", "expected_revision": revision, "changes": {field: rows}},
            }, profile)

        expected = {**native, **changes}
        desired, updated = prepare(changes)
        self.assertEqual(desired, {field: expected})
        self.assertEqual(updated["Skills"], {"Party Buffs": expected, "Protection": False})
        self.assertEqual(updated["Lure"], saved["Lure"])
        self.assertEqual(saved["Skills"]["Party Buffs"]["Str"], ["Legacy ", "Legacy "])
        self.assertEqual(prepare({"Int": []})[0][field]["Int"], [])
        self.assertIsNone(prepare(changes, updated))
        for invalid in ({}, {"str": []}, {"Int": ["Cleric"]}, {"Int": "Bard"},
                        {"Str": ["Bard.*"]}, {"Str": ["Bard", "Bard"]}, {"Str": ["Legacy "] * 3}):
            self.assertIsNone(prepare(invalid))
        self.assertEqual(self.plugin.attack_fields({"Skills": {"Party Buffs": {}}}), {field: {}})
        self.assertIsNone(self.plugin.attack_fields({"Skills": {"Party Buffs": {"Str": ["Bard", 42]}}}))

    def test_attack_skill_choices_join_exact_catalog_rows_and_validate_membership(self):
        config_dir = self.root / "Config"
        config_dir.mkdir()
        data_dir = self.root / "Data"
        data_dir.mkdir()
        with sqlite3.connect(data_dir / "Legion.db3") as db:
            db.executescript("""
                CREATE TABLE mastery(id INTEGER, type TEXT);
                INSERT INTO mastery VALUES(257,'Weapon');
                CREATE TABLE skills(id INTEGER, group_id INTEGER, mastery INTEGER, skillgroup INTEGER,
                    name TEXT, level INTEGER, servername TEXT, attack_type INTEGER, attack_hits INTEGER,
                    target_required INTEGER, duration INTEGER, attributes TEXT);
                INSERT INTO skills VALUES
                    (99,20,257,1,'Debuff',18,'DEBUFF',0,0,0,0,'1886876788,6645362'),
                    (100,21,257,1,'Guard ',20,'GUARD',0,0,1,5000,'1836542056'),
                    (110,22,257,1,'Revive',26,'REVIVE',0,0,1,0,'1751474540,1919251317'),
                    (120,23,257,1,'Fire ',32,'SKILL_CH_FIRE_FIXTURE',8,1,0,5000,NULL),
                    (125,24,257,1,'Wizard fixture',33,'SKILL_EU_WIZ_FIXTURE',8,1,0,5000,NULL),
                    (130,25,257,1,'Poison fixture',34,'SKILL_EU_ROG_POISON_FIXTURE',8,1,0,5000,NULL),
                    (201,30,257,2,'Unlearned',55,'LATER',5,1,1,0,NULL);
            """)
        native = {1: {"name": "Normal Attack", "mastery": 0, "level": 0, "servername": "SKILL_PUNCH_01"},
                  99: {"name": "Debuff", "mastery": 257, "level": 18, "servername": "DEBUFF"},
                  100: {"name": "Guard ", "mastery": 257, "level": 20, "servername": "GUARD"},
                  110: {"name": "Revive", "mastery": 257, "level": 26, "servername": "REVIVE"},
                  120: {"name": "Fire ", "mastery": 257, "level": 32, "servername": "SKILL_CH_FIRE_FIXTURE"},
                  125: {"name": "Wizard fixture", "mastery": 257, "level": 33, "servername": "SKILL_EU_WIZ_FIXTURE"},
                  130: {"name": "Poison fixture", "mastery": 257, "level": 34,
                        "servername": "SKILL_EU_ROG_POISON_FIXTURE"}}
        config = {"mastery_catalogs": {"Legion": "Legion.db3"}}
        me = {"server": "Legion", "locale": 22}
        saved = {"Skills": {"sNormal": ["Old", "Old"], "bNormal": [], "Resurrect": [], "Healing": [],
                            "Imbue": "Saved fixture", "Bad Status": "Saved cure"}}
        observed = self.plugin.attack_fields(saved)
        with patch.object(self.plugin, "CONFIG", config_dir / "Sroster.json"), \
             patch.object(self.plugin.phBot, "get_skills", return_value=native, create=True) as read:
            frame = self.plugin.mastery_observation(config, me, {257: {"name": "Weapon", "level": 55}}, native)
            self.assertTrue(frame["skill_groups_available"])
            self.assertEqual({row["id"]: row.get("skill_groups") for row in frame["skills"]},
                             {1: ["attack"], 99: ["attack"], 100: ["buff", "healing"], 110: ["resurrect"],
                              120: ["imbue"], 125: None, 130: ["imbue"]})
            self.assertNotIn("skill_groups_available", self.plugin.mastery_observation(
                config, {**me, "locale": 1}, {257: {"name": "Weapon", "level": 55}}, native))
            changes = {"skills.sNormal": ["Old", "Normal Attack", "Guard "], "skills.Resurrect": ["Revive"],
                       "skills.Healing": ["Guard "], "skills.Imbue": "Fire ", "skills.Bad Status": "Guard "}
            desired, updated = self.plugin.edit_attack(saved, observed, changes, config=config, me=me)
            self.assertEqual(desired, {**observed, **changes})
            self.assertEqual(updated["Skills"]["sNormal"], changes["skills.sNormal"])
            self.assertEqual(updated["Skills"]["Imbue"], "Fire ")
            self.assertEqual(updated["Skills"]["Bad Status"], "Guard ")
            self.assertIsNotNone(self.plugin.edit_attack(saved, observed, {"skills.Imbue": "Poison fixture"},
                                                         config=config, me=me))
            for invalid in ({"skills.bNormal": ["Guard"]}, {"skills.sNormal": ["Guard ", "Guard "]},
                            {"skills.sNormal": ["Unlearned"]}, {"skills.Resurrect": ["Guard "]},
                            {"skills.Healing": ["Normal Attack"]}, {"skills.sNormal": ["Old", "Old", "Old"]},
                            {"skills.Imbue": "Fire"}, {"skills.Imbue": "Wizard fixture"},
                            {"skills.Bad Status": "Guard"}, {"skills.Bad Status": "Normal Attack"}):
                self.assertIsNone(self.plugin.edit_attack(saved, observed, invalid, config=config, me=me))
            self.assertIsNone(self.plugin.edit_attack(saved, observed, changes, config=config, me={**me, "locale": 1}))
            native[110]["servername"] = "OTHER_LOCALE"
            self.assertIsNone(self.plugin.edit_attack(saved, observed, changes, config=config, me=me))
            read.return_value = None
            self.assertEqual(self.plugin.edit_attack(saved, observed, {"skills.sNormal": []}, config=config, me=me)[0]["skills.sNormal"], [])
            self.assertEqual(self.plugin.edit_attack(saved, observed, {"skills.Imbue": ""}, config=config, me=me)[0]["skills.Imbue"], "")
            self.assertEqual(self.plugin.edit_attack(saved, observed, {"skills.Bad Status": ""}, config=config, me=me)[0]["skills.Bad Status"], "")

    def test_attack_projection_and_edits_preserve_exact_native_order_and_profile_scope(self):
        fields_path = Path(__file__).resolve().parents[2] / "backend" / "src" / "attack-fields.json"
        catalog = json.loads(fields_path.read_text())
        self.assertEqual(
            {field["key"]: (field["unit"], field.get("max")) for field in catalog},
            {f"{prefix}.{key}": rule for prefix, fields in self.plugin.ATTACK_FIELDS.items()
             for key, rule in fields.items()},
        )
        profile = {
            "Skills": {"CastInOrder": True, "sNormal": ["Slice ", "Slash", "Slice "], "bNormal": [],
                       "HealPartyHP": 80, "EmergencyBuffMPPercent": 110, "ID": {"local": "private"},
                       "ProtectPartyMembersList": ["OldPartyMember"], "ProtectPartyName": "SingleTarget",
                       "DOT Count": 0, "DOT": {"local": False}, "CastMirrorReflect": True,
                       "ProtectPartyMembers": True, "StartPartyBuffNearby": False, "StopPartyBuffNearby": True,
                       "StartStopPartyBuffList": ["Legacy "]},
            "Auto Resurrect": {"ResurrectList": ["Bard"]},
            "Town": {"AutoAcceptRes": False, "Return": {"HP": True}},
            "Lure": {"LureWalkAmount": 12.5, "LureScript": "Private route.txt",
                     "StopLurePartyMembersNotNear": False, "StopLurePartyMembersNotNearList": ["Legacy ", "Legacy "]},
        }
        current = self.plugin.attack_fields(profile)
        self.assertEqual(current["skills.sNormal"], ["Slice ", "Slash", "Slice "])
        self.assertEqual(current["skills.bNormal"], [])
        self.assertNotIn("skills.EmergencyBuffMPPercent", current)
        self.assertNotIn("Private route.txt", json.dumps(current))
        revision = self.plugin.attack_revision(self.plugin.game_session_id(self.plugin.game_epoch), "Hunt", current)
        changes = {"skills.sNormal": ["Slash", "Slice ", "Slice "], "skills.HealPartyHP": 72,
                   "town.AutoAcceptRes": True, "lure.LureWalkAmount": 18.25,
                   "skills.ProtectPartyMembersList": [], "revive.ResurrectList": ["Bard", "Cleric"],
                   "skills.ProtectPartyName": "", "skills.StartStopPartyBuffList": ["Bard", "Legacy "],
                   "skills.DOT Count": 100, "skills.CastMirrorReflect": False,
                   "lure.StopLurePartyMembersNotNearList": ["Bard", "Legacy "]}
        command = {"action": "set_attack", "parameters": {"profile": "Hunt", "expected_revision": revision,
                                                          "changes": changes}}
        desired, updated = self.plugin.prepare_profile_edit(self.config, {}, command, profile)
        self.assertEqual(desired, {**current, **changes})
        self.assertEqual(updated["Town"]["Return"], profile["Town"]["Return"])
        self.assertEqual(updated["Lure"]["LureScript"], profile["Lure"]["LureScript"])
        self.assertFalse(updated["Lure"]["StopLurePartyMembersNotNear"])
        self.assertEqual(updated["Lure"]["StopLurePartyMembersNotNearList"], ["Bard", "Legacy "])
        self.assertEqual(updated["Skills"]["ID"], profile["Skills"]["ID"])
        self.assertEqual(updated["Skills"]["DOT"], {"local": False})
        self.assertEqual(updated["Skills"]["ProtectPartyName"], "")
        self.assertTrue(updated["Skills"]["ProtectPartyMembers"])
        self.assertFalse(updated["Skills"]["StartPartyBuffNearby"])
        self.assertTrue(updated["Skills"]["StopPartyBuffNearby"])
        self.assertEqual(updated["Skills"]["StartStopPartyBuffList"], ["Bard", "Legacy "])
        self.assertEqual(updated["Skills"]["ProtectPartyMembersList"], [])
        self.assertEqual(updated["Auto Resurrect"]["ResurrectList"], ["Bard", "Cleric"])
        self.assertEqual(self.plugin.prepare_profile_edit(self.config, {}, {**command, "parameters": {
            **command["parameters"], "changes": {"skills.sNormal": ["Slash"]},
        }}, profile)[0]["skills.sNormal"], ["Slash"])
        for invalid in ({"skills.sNormal": ["Slice", "Slash", "Slice "]},
                        {"skills.HealPartyHP": 101}, {"lure.CastSkill": True}, {"town.Return": False},
                        {"skills.DOT Count": 101}, {"skills.DOT Count": True},
                        {"skills.ProtectPartyName": "Bard.*"}, {"skills.StartStopPartyBuffList": ["Bard", "Bard"]},
                        {"lure.StopLurePartyMembersNotNearList": ["Bard.*"]},
                        {"lure.StopLurePartyMembersNotNearList": ["Legacy ", "Legacy ", "Legacy "]},
                        {"revive.ResurrectList": ["Bard.*"]},
                        {"skills.ProtectPartyMembersList": ["OldPartyMember", "OldPartyMember"]}):
            command["parameters"]["changes"] = invalid
            self.assertIsNone(self.plugin.prepare_profile_edit(self.config, {}, command, profile))
        command["parameters"]["changes"] = changes
        self.assertIsNone(self.plugin.prepare_profile_edit(self.config, {}, command, updated))

    def test_scrolls_misc_and_monster_toggles_preserve_native_siblings(self):
        profile = {
            "Scrolls": {"Accuracy": False, "EXPTickets": False, "ScrollsBottingOnly": True,
                        "Premium": False, "Private": "fixture"},
            "Town": {"StopDeath": True, "StopDieAmount": 0, "StopDeathJustice": False,
                     "RemoveBerserk": True, "RemoveInvisible": 1, "Return": {"Inventory": True}},
            "Skills": {"StopBotGreyBar50": False, "StopBotGreyBar": False, "sNormal": ["Slice"]},
            "Loop": {"Only Repair Equipped": False, "DisconnectGMSpawn": True, "Script": {}},
            "Monster Priority": {"Priority": False},
            "Attack Quest Monster": True,
            "Monster Preferences": [{"local": "fixture"}],
        }
        saved = self.plugin.protection_fields(profile)
        self.assertEqual(saved, {
            "return.Inventory": True, "scroll.Accuracy": False, "scroll.EXPTickets": False,
            "scroll.ScrollsBottingOnly": True, "scroll.Premium": False,
            "town.StopDeath": True, "town.StopDieAmount": 0, "town.StopDeathJustice": False,
            "town.RemoveBerserk": True, "skills.StopBotGreyBar50": False, "skills.StopBotGreyBar": False,
            "loop.Only Repair Equipped": False, "loop.DisconnectGMSpawn": True,
            "monster.Priority": False, "target.Attack Quest Monster": True,
        })
        self.assertIsNone(self.plugin.protection_fields({"Loop": {"Something Else": True}, "Skills": {"sNormal": []}}))
        changes = {"scroll.Accuracy": True, "scroll.EXPTickets": True, "town.StopDieAmount": 1000,
                   "skills.StopBotGreyBar": True, "loop.Only Repair Equipped": True,
                   "monster.Priority": True, "target.Attack Quest Monster": False}
        session = self.plugin.game_session_id(self.plugin.game_epoch)
        arguments = {"profile": "Hunt", "expected_revision": self.plugin.protection_revision(session, "Hunt", saved),
                     "changes": changes}
        command = {"action": "set_protection", "parameters": arguments}
        observed, updated = self.plugin.prepare_profile_edit(self.config, {}, command, profile)
        self.assertEqual(observed, {**saved, **changes})
        self.assertEqual(updated["Scrolls"], {**profile["Scrolls"], "Accuracy": True, "EXPTickets": True})
        self.assertEqual(updated["Town"], {**profile["Town"], "StopDieAmount": 1000})
        self.assertEqual(updated["Skills"]["sNormal"], profile["Skills"]["sNormal"])
        self.assertEqual(updated["Monster Preferences"], profile["Monster Preferences"])
        self.assertTrue(self.plugin.town_fields(updated)["loop.Only Repair Equipped"])
        self.assertNotEqual(self.plugin.town_revision(session, "Hunt", self.plugin.town_fields(profile)),
                            self.plugin.town_revision(session, "Hunt", self.plugin.town_fields(updated)))
        self.assertIsNone(self.plugin.prepare_profile_edit(self.config, {}, command, updated))
        for invalid in ({"town.StopDieAmount": 1001}, {"town.StopDieAmount": True}, {"scroll.Accuracy": 1},
                        {"town.RemoveInvisible": True}, {"monster.Priority": "true"}):
            self.assertIsNone(self.plugin.edit_protection(profile, saved, invalid))

    def test_protection_publishes_and_writes_only_current_observed_native_fields(self):
        from uuid import uuid4

        target = {"server": "Legion", "name": "Blade"}
        me = self.plugin.get_character_data()
        self.plugin.get_profile.return_value = "Hunt"
        config = {**self.config, "command_characters": [{**target, "settings": ["protection"]}]}
        self.plugin.CONFIG.write_text(json.dumps(config))
        scope = self.plugin.event_scope(config, "Legion", "Blade", me["account_id"])
        self.plugin.active_game_frame = (scope, int(time.time()))
        base = self.root / "Legion_Blade.Hunt.json"
        hold = self.root / "Legion_Blade.SrosterMasteryWrite.json"
        initial = {
            "AutoPotions": {"UseHP": True, "HPUsePercent": 80.5, "HPUseDelay": 500, "Unmapped": 14},
            "Town": {
                "Return": {"Inventory": True, "Pick Pet Full": False, "ReturnAtTime": "00:00",
                           "ReturnStyriaTimeUTC": "18:30", "ReturnStyriaDaysUTC": 9},
                "Repair": {"Other": 5},
                "Switch Primary Weapon": False,
            },
            "Auto Resurrect": {"ReturnIfNotResd": True, "ReturnIfNotResdMinutes": 2, "UseResurrectionScroll": False,
                               "UseResurrectionScrollDelay": 60, "ResurrectList": ["Bard"]},
            "Berserk": {"Attacking": True, "Attacking Amount": 0, "Full": True,
                        "Full Not Attacking": False, "Script": False, "Other": 9},
            "Devil's Spirit": {"Attacking": False, "Attacking Amount": 2_147_483_647,
                               "Ready": False, "Giant": True, "Pillars": "invalid"},
            "Stat Points": {"Add": False, "Str": 2},
            "Other Settings": {"threshold": 42},
        }
        base.write_text(json.dumps(initial))

        def switch(profile):
            if profile == self.plugin.PROFILE_HOLD:
                saved = json.loads(base.read_text())
                saved["Other Settings"]["threshold"] = 50
                base.write_text(json.dumps(saved))
            self.plugin.get_profile.return_value = profile
            path.return_value = str(hold if profile == self.plugin.PROFILE_HOLD else base)

        def report(cfg):
            data = self.plugin.collect(me)
            data["bot_controls"] = True
            self.plugin.publish(cfg, data, {}, protection=(str(base), base.name))
            snapshot = next(call.args for call in reversed(post.call_args_list)
                            if len(call.args) >= 3 and call.args[2] == "protection")
            self.assertEqual(snapshot[2:], ("protection", scope[-1]))
            return data, snapshot[1]

        def dispatch(revision, changes):
            command = {**target, "action": "set_protection", "id": str(uuid4()), "expires": int(time.time()) + 50,
                       "_local_session": (scope, self.plugin.game_epoch),
                       "parameters": {"profile": "Hunt", "expected_revision": revision, "changes": changes}}
            self.plugin.pending.put((config, target, command))
            self.plugin.handle_command()
            return command["id"]

        with patch.object(self.plugin.phBot, "set_profile", create=True, side_effect=switch) as toggle, \
             patch.object(self.plugin.phBot, "get_config_path", create=True, return_value=str(base)) as path, \
             patch.object(self.plugin, "post") as post, patch.object(self.plugin.threading, "Thread") as worker:
            data, frame = report(config)
            revision = data["protection_edit_revision"]
            self.assertEqual(frame["revision"], revision)
            before = self.plugin.protection_fields(initial)
            self.assertEqual(frame["values"], before)
            self.assertEqual(data["protection_edit_keys"], sorted(before))
            self.assertEqual(before["return.ReturnAtTime"], "00:00")
            self.assertEqual(before["return.ReturnStyriaTimeUTC"], "18:30")
            self.assertNotIn("return.ReturnStyriaDaysUTC", before)
            self.assertNotIn("revive.ResurrectList", before)
            activation = {
                key: value for key, value in before.items() if key.startswith(("berserk.", "spirit."))
            }
            self.assertEqual(activation, {
                "berserk.Attacking": True, "berserk.Attacking Amount": 0, "berserk.Full": True,
                "berserk.Full Not Attacking": False, "berserk.Script": False, "spirit.Attacking": False,
                "spirit.Attacking Amount": 2_147_483_647, "spirit.Ready": False, "spirit.Giant": True,
            })

            for bad in (
                {"MPUseDelay": 200}, {"UseHP": 1}, {"stat.Str": 1001}, {"return.Inventory": "off"},
                {"berserk.Attacking Amount": True}, {"spirit.Attacking Amount": -1},
                {"spirit.Attacking Amount": 0.5}, {"berserk.Attacking Amount": 2_147_483_648},
                {"berserk.Attacking": 0}, {"spirit.Pillars": True},
                {"return.ReturnAtTime": "24:00"}, {"return.ReturnAtTime": "9:30"},
                {"return.ReturnAtTime": "09:30\n"}, {"return.ReturnStyriaTimeUTC": "12:30:00"},
                {"return.ReturnStyriaTimeUTC": 1230}, {"return.ReturnStyriaDaysUTC": 5},
                {"revive.UseResurrectionScroll": 1}, {"revive.UseResurrectionScrollDelay": 86401},
                {"revive.ReturnIfNotResdMinutes": -1}, {"town.Switch Primary Weapon": "true"},
            ):
                failed = dispatch(revision, bad)
                self.assertEqual(worker.call_args.kwargs["args"], (config, target, failed, False))
            toggle.assert_not_called()
            worker.reset_mock()

            changes = {"UseHP": False, "HPUsePercent": 50.25, "HPUseDelay": 0, "return.Inventory": False,
                       "return.Pick Pet Full": True, "berserk.Full Not Attacking": True,
                       "berserk.Attacking Amount": 4, "spirit.Attacking": True, "spirit.Attacking Amount": 0,
                       "spirit.Ready": True, "stat.Add": True, "stat.Str": 3,
                       "return.ReturnAtTime": "23:59", "return.ReturnStyriaTimeUTC": "00:00",
                       "revive.ReturnIfNotResd": False, "revive.ReturnIfNotResdMinutes": 0,
                       "revive.UseResurrectionScroll": True, "revive.UseResurrectionScrollDelay": 86400,
                       "town.Switch Primary Weapon": True}
            saved = dispatch(revision, changes)
            toggle.assert_called_once_with(self.plugin.PROFILE_HOLD)
            worker.assert_not_called()
            self.assertTrue(self.plugin.profile_writer.tick())
            self.assertFalse(self.plugin.profile_writer.tick())
            self.assertEqual(worker.call_args.kwargs["args"], (config, target, saved, True))
            self.assertEqual(worker.call_args.kwargs["kwargs"]["expected_credential"], scope[-1])
            self.assertFalse(hold.exists())
            after = json.loads(base.read_text())
            self.assertEqual(self.plugin.protection_fields(after), {**before, **changes})
            self.assertEqual(after["AutoPotions"]["Unmapped"], 14)
            self.assertEqual(after["Town"]["Repair"], initial["Town"]["Repair"])
            self.assertEqual(after["Town"]["Return"], {
                **initial["Town"]["Return"], "Inventory": False, "Pick Pet Full": True,
                "ReturnAtTime": "23:59", "ReturnStyriaTimeUTC": "00:00",
            })
            self.assertTrue(after["Town"]["Switch Primary Weapon"])
            self.assertEqual(after["Auto Resurrect"], {
                **initial["Auto Resurrect"], "ReturnIfNotResd": False, "ReturnIfNotResdMinutes": 0,
                "UseResurrectionScroll": True, "UseResurrectionScrollDelay": 86400,
            })
            self.assertEqual(after["Berserk"], {
                **initial["Berserk"], "Full Not Attacking": True, "Attacking Amount": 4,
            })
            self.assertEqual(after["Devil's Spirit"], {
                **initial["Devil's Spirit"], "Attacking": True, "Attacking Amount": 0, "Ready": True,
            })
            self.assertEqual(after["Other Settings"]["threshold"], 50)
            backup = json.loads(base.with_suffix(".json.sroster.bak").read_text())
            self.assertEqual(self.plugin.protection_fields(backup), before)
            self.assertEqual(backup["Other Settings"]["threshold"], 50)

            data, frame = report(config)
            self.assertNotEqual(data["protection_edit_revision"], revision)
            self.assertEqual(frame["values"], {**before, **changes})
            self.plugin.profile_writer.next_restore = 0
            stale = dispatch(data["protection_edit_revision"], {"UseHP": True})
            after["Devil's Spirit"]["Attacking Amount"] = 6
            base.write_text(json.dumps(after))
            self.assertTrue(self.plugin.profile_writer.tick())
            self.assertFalse(self.plugin.profile_writer.tick())
            self.assertEqual(worker.call_args.kwargs["args"], (config, target, stale, False))
            self.assertEqual(json.loads(base.read_text()), after)

            data, frame = report({**config, "command_characters": [target]})
            self.assertNotIn("protection_edit_revision", data)
            self.assertIsNone(frame["revision"])
            self.assertEqual(frame["values"], self.plugin.protection_fields(after))

    def test_stone_history_pairs_only_matching_native_requests_and_results(self):
        plugin = self.plugin
        me = dict(plugin.get_character_data(), locale=plugin.VSRO)
        plugin.get_character_data.return_value = me
        target = {"server": "Legion", "name": "Blade"}
        config = {**self.config, "alchemy_stone_characters": [target]}
        plugin.CONFIG.write_text(json.dumps(config))
        scope = plugin.event_scope(config, me["server"], me["name"], me["account_id"])
        plugin.active_game_frame = (scope, int(time.time()))
        slots = plugin.get_inventory.return_value["items"]
        slots[14] = {"model": 100}
        slots[15] = {"model": 200}
        catalog = {
            100: {"name": "Native Sword", "tid1": 1, "tid2": 6},
            200: {"name": "Native Magic Stone", "tid1": 3, "tid2": 11, "tid3": 1},
            201: {"name": "Native Attribute Stone", "tid1": 3, "tid2": 11, "tid3": 2},
        }
        magic = bytes((2, 4, 2, 14, 15))
        attribute = bytes((2, 5, 2, 14, 15))
        success = bytes((1, 2, 1, 14)) + struct.pack("<IIBQI", 0, 100, 3, 0, 100) + bytes((0, 1, 0, 2, 0))
        failed = bytes((2, 0x23, 0x54))
        with patch.object(plugin.phBot, "get_item", side_effect=catalog.get, create=True), \
             patch.object(plugin.time, "monotonic", return_value=0) as clock:
            plugin.handle_joymax(0xB151, success)
            self.assertFalse(plugin.event_buffer)
            plugin.handle_silkroad(0x7150, magic)
            plugin.handle_joymax(0xB151, success)
            stamped, event, _ = plugin.event_buffer[-1]
            self.assertEqual(stamped, scope)
            self.assertEqual(event["label"], "Native Sword")
            self.assertEqual(event["amount"], 3)
            self.assertEqual(event["alchemy_session"], plugin.game_session_id(plugin.game_epoch))
            self.assertEqual(event["alchemy_attempt"], {"slot": 14, "success": True, "model": 100,
                "stone": {"kind": "magic", "model": 200, "name": "Native Magic Stone"}})
            plugin.handle_joymax(0xB151, success)
            plugin.handle_silkroad(0x7151, attribute)
            plugin.handle_joymax(0xB151, failed)
            self.assertEqual(len(plugin.event_buffer), 1)

            slots[15] = {"model": 201}
            plugin.handle_silkroad(0x7151, attribute)
            plugin.handle_joymax(0xB151, failed)
            event = plugin.event_buffer[-1][1]
            self.assertIsNone(event["amount"])
            self.assertFalse(event["alchemy_attempt"]["success"])
            self.assertEqual(event["alchemy_attempt"]["stone"]["name"], "Native Attribute Stone")
            for reply in (bytes((2, 0x14, 0x54)), success[:-1], bytes((1, 1))):
                plugin.handle_silkroad(0x7151, attribute)
                plugin.handle_joymax(0xB151, reply)
            plugin.handle_silkroad(0x7151, attribute)
            plugin.handle_silkroad(0x7151, attribute)
            plugin.handle_joymax(0xB151, failed)
            clock.return_value = 11
            plugin.handle_silkroad(0x7151, attribute)
            clock.return_value = 22
            plugin.handle_joymax(0xB151, failed)
            plugin.handle_silkroad(0x7151, attribute)
            plugin.joined_game()
            plugin.handle_joymax(0xB151, failed)
            self.assertEqual(len(plugin.event_buffer), 2)

    def test_alchemy_queue_revalidates_item_and_tracks_only_confirmed_native_commands(self):
        from uuid import uuid4
        target = {"server": "Legion", "name": "Blade"}
        me = self.plugin.get_character_data()
        entry = {**target, "actions": list(self.plugin.ALCHEMY_ACTIONS)}
        config = {**self.config, "command_characters": [entry]}
        self.plugin.CONFIG.write_text(json.dumps(config))
        scope = self.plugin.event_scope(config, "Legion", "Blade", me["account_id"])
        session = (scope, self.plugin.game_epoch)
        self.plugin.active_game_frame = (scope, int(time.time()))
        slots = self.plugin.get_inventory.return_value["items"]
        sword = {"model": 100, "servername": "ITEM_TEST_SWORD", "name": "Sword", "plus": 3, "quantity": 1}
        slots[14] = sword

        def report():
            return self.plugin.remote_alchemy.report(config, me, session)

        def run(action, parameters, local=session):
            cmd = {**target, "action": action, "id": str(uuid4()), "expires": int(time.time()) + 50,
                   "parameters": parameters, "_local_session": local}
            self.plugin.pending.put((config, target, cmd))
            self.plugin.handle_command()
            self.assertEqual(worker.call_args.kwargs["kwargs"]["expected_credential"], scope[-1])
            return worker.call_args.kwargs["args"][-1]

        with patch.multiple(self.plugin.phBot, create=True,
                get_item=MagicMock(return_value={"tid1": 1, "tid2": 6}),
                add_alchemy=MagicMock(return_value=True), start_alchemy=MagicMock(return_value=True),
                stop_alchemy=MagicMock(return_value=True), reset_alchemy=MagicMock(return_value=True)), \
             patch.object(self.plugin.threading, "Thread") as worker:
            first = report()
            expected = {"slot": 14, "expected_revision": first["alchemy_plus_items"]["14"], "target": 5,
                        "success_ms": 2000, "failure_ms": 5000, "attempts": 100, "powder_from": 0,
                        "astral_from": None, "steady_from": None, "immortal_from": 4, "lucky_from": None,
                        "skip_failure": True, "stop_destroyed": True}
            self.assertFalse(run("add_alchemy_plus", expected, (scope, self.plugin.game_epoch + 1)))
            slots[14] = {**sword, "plus": 4}
            self.assertFalse(run("add_alchemy_plus", expected))
            self.plugin.phBot.add_alchemy.assert_not_called()
            slots[14] = sword
            self.assertTrue(run("add_alchemy_plus", expected))
            self.plugin.phBot.add_alchemy.assert_called_once_with({"type": "plus", "slot": 14, "stop": 5,
                "success": 2000, "failure": 5000, "powder": 0, "astral": -1, "steady": -1, "immortal": 4,
                "lucky": -1, "stop_attempt": 100, "skip_fail": 1, "stop_destroyed": 1})
            self.assertFalse(run("add_alchemy_plus", expected))
            self.assertFalse(run("clear_alchemy_queue", {"expected_revision": first["alchemy_clear_revision"]}))
            start = {"expected_revision": report()["alchemy_start_revision"]}
            slots[14] = None
            self.assertFalse(report()["alchemy_queue"][0]["ready"])
            self.assertFalse(run("start_alchemy", start))
            slots[14] = sword
            self.assertTrue(run("start_alchemy", start))
            self.assertNotIn("alchemy_clear_revision", report())
            sword["plus"] = 4
            self.plugin.alchemy_update(14, True, 4)
            event = self.plugin.event_buffer[-1][1]
            self.assertEqual(event["label"], "Sword")
            self.assertEqual(event["kind"], "alchemy_attempt")
            self.assertEqual(event["alchemy_attempt"], {"slot": 14, "success": True, "model": 100})
            self.assertTrue(report()["alchemy_queue"][0]["ready"])
            slots[14] = None
            self.plugin.alchemy_update(14, False, 0)
            event = self.plugin.event_buffer[-1][1]
            self.assertEqual(event["alchemy_attempt"], {"slot": 14, "success": False, "model": 100})
            self.assertTrue(run("stop_alchemy", {}))
            self.plugin.alchemy_update(14, False, 0)
            event = self.plugin.event_buffer[-1][1]
            self.assertIsNone(event["label"])
            self.assertEqual(event["alchemy_attempt"], {"slot": 14, "success": False})
            self.assertTrue(run("clear_alchemy_queue", {"expected_revision": report()["alchemy_clear_revision"]}))
            self.assertEqual(report()["alchemy_queue"], [])
            self.plugin.phBot.reset_alchemy.assert_called_once_with()

    def test_alchemy_reviews_follow_confirmed_carried_slot_changes(self):
        plugin = self.plugin
        me = plugin.get_character_data()
        me["locale"] = plugin.VSRO
        target = {"server": me["server"], "name": me["name"]}
        config = {**self.config, "command_characters": [{**target, "actions": list(plugin.ALCHEMY_ACTIONS)}]}
        plugin.CONFIG.write_text(json.dumps(config))
        scope = plugin.event_scope(config, me["server"], me["name"], me["account_id"])
        session = scope, plugin.game_epoch
        plugin.active_game_frame = scope, int(time.time())
        slots = plugin.get_inventory.return_value["items"]
        sword = {"model": 100, "servername": "ITEM_TEST_SWORD", "name": "Sword", "plus": 3, "quantity": 1}
        slots[14], slots[15] = sword.copy(), sword.copy()
        alchemy = plugin.remote_alchemy

        def report():
            return alchemy.report(config, me, session)

        def execute(action, parameters):
            return alchemy.execute(config, me, {"action": action, "parameters": parameters, "_local_session": session})

        def add(revision):
            return execute("add_alchemy_plus", {"slot": 14, "expected_revision": revision, "target": 5,
                "success_ms": 2000, "failure_ms": 5000, "attempts": 100, "powder_from": None,
                "astral_from": None, "steady_from": None, "immortal_from": None, "lucky_from": None,
                "skip_failure": False, "stop_destroyed": True})

        def move(source, destination):
            plugin.handle_joymax(0xB034, struct.pack("<BBBBHB", 1, 0, source, destination, 1, 0))

        with patch.multiple(plugin.phBot, create=True, get_item=MagicMock(return_value={"tid1": 1, "tid2": 6}),
                            add_alchemy=MagicMock(return_value=True), start_alchemy=MagicMock(return_value=True),
                            reset_alchemy=MagicMock(return_value=True)):
            first = report()["alchemy_plus_items"]["14"]
            plugin.next_report = 10 ** 10
            move(7, 13)
            plugin.handle_joymax(0xB034, b"\x02\x00")  # Native refusal.
            self.assertEqual(report()["alchemy_plus_items"]["14"], first)
            self.assertEqual(plugin.next_report, 10 ** 10)
            slots[14], slots[15] = slots[15], slots[14]
            move(14, 15)
            self.assertLess(plugin.next_report, 10 ** 10)
            self.assertFalse(add(first))
            plugin.phBot.add_alchemy.assert_not_called()
            self.assertTrue(add(report()["alchemy_plus_items"]["14"]))
            start = {"expected_revision": report()["alchemy_start_revision"]}
            move(7, 13)
            self.assertEqual(report()["alchemy_start_revision"], start["expected_revision"])

            # Its second move affects the queued slot while every reported item field stays the same.
            plugin.handle_joymax(0xB034, struct.pack("<BBBBHBBBBH", 1, 0, 7, 13, 1, 1, 0, 15, 14, 1))
            changed = report()
            self.assertFalse(changed["alchemy_queue"][0]["ready"])
            self.assertNotIn("alchemy_start_revision", changed)
            self.assertFalse(execute("start_alchemy", start))
            plugin.phBot.start_alchemy.assert_not_called()
            self.assertTrue(execute("clear_alchemy_queue", {"expected_revision": changed["alchemy_clear_revision"]}))

            self.assertTrue(add(report()["alchemy_plus_items"]["14"]))
            self.assertTrue(execute("start_alchemy", {"expected_revision": report()["alchemy_start_revision"]}))
            slots[14]["plus"] = 4
            plugin.alchemy_update(14, True, 4)
            self.assertTrue(report()["alchemy_queue"][0]["ready"])
            # An unreadable successful player-inventory change withholds identity for the whole bag.
            plugin.handle_joymax(0xB034, b"\x01\x00\x0e")
            plugin.alchemy_update(14, True, 4)
            self.assertFalse(report()["alchemy_queue"][0]["ready"])
            self.assertNotIn("model", plugin.event_buffer[-1][1]["alchemy_attempt"])
            self.assertIsNone(plugin.event_buffer[-1][1]["label"])

            plugin.game_epoch += 1
            rebound = alchemy.report(config, me, (scope, plugin.game_epoch))
            self.assertEqual(rebound["alchemy_queue"], [])
            self.assertNotEqual(rebound["alchemy_plus_items"]["14"], first)

    def test_auto_trade_rechecks_profile_and_login_and_keeps_native_state_independent(self):
        from uuid import uuid4
        target = {"server": "Legion", "name": "Blade"}
        me = self.plugin.get_character_data()
        me.update(botting=True, trading=False)
        entry = {**target, "actions": ["start_trade"]}
        config = {**self.config, "command_characters": [entry]}
        scope = self.plugin.event_scope(config, "Legion", "Blade", me["account_id"])
        self.plugin.active_game_frame = (scope, int(time.time()))
        expected = {"expected_profile": "Default"}
        profile_path = self.root / "Legion_Blade.Default.json"
        session = self.plugin.game_session_id(self.plugin.game_epoch)

        def save_loop(rows):
            saved = {"Trade": {"Loop": rows}}
            profile_path.write_text(json.dumps(saved))
            return self.plugin.trade_loop_snapshot(saved, "Default", session)

        def run(action, parameters, epoch=None):
            cmd = {**target, "id": str(uuid4()), "action": action, "expires": int(time.time()) + 50,
                   "parameters": parameters, "_local_session": (scope, self.plugin.game_epoch if epoch is None else epoch)}
            self.plugin.CONFIG.write_text(json.dumps(config))
            self.plugin.pending.put((config, target, cmd))
            self.plugin.handle_command()
            self.assertEqual(worker.call_args.kwargs["kwargs"]["expected_credential"], scope[-1])
            return worker.call_args.kwargs["args"][-1]

        with patch.object(self.plugin.phBot, "start_trade", create=True, return_value=False) as start, \
             patch.object(self.plugin.phBot, "stop_trade", create=True, return_value=True) as stop, \
             patch.object(self.plugin.phBot, "get_config_path", create=True, return_value=str(profile_path)), \
             patch.object(self.plugin.threading, "Thread") as worker:
            self.assertFalse(run("start_trade", expected, self.plugin.game_epoch + 1))
            self.assertFalse(run("start_trade", {"expected_profile": "Past"}))
            self.assertFalse(run("start_trade", {**expected, "script": "unexpected"}))
            me["dead"] = True
            self.assertFalse(run("start_trade", expected))
            me["dead"] = False
            self.assertFalse(run("stop_trade", {}))
            start.assert_not_called()
            stop.assert_not_called()

            self.assertFalse(run("start_trade", expected))
            start.assert_called_once_with()
            start.return_value = True
            self.assertTrue(run("start_trade", expected))
            self.assertFalse(self.plugin.collect(me)["trading"])
            self.assertTrue(self.plugin.collect(me)["botting"])

            empty = save_loop([])
            self.assertEqual(empty["runs"], 0)
            self.assertFalse(run("start_trade", {**expected, "expected_loop_revision": empty["revision"]}))
            self.assertFalse(run("start_trade", expected))
            # Opaque fixture rows exercise ordering without assuming phBot's row fields.
            routes = [{"fixture": "first"}, {"fixture": "second"}]
            selected = save_loop(routes)
            reviewed = {**expected, "expected_loop_revision": selected["revision"]}
            revised = save_loop(list(reversed(routes)))
            self.assertEqual(revised["runs"], selected["runs"])
            self.assertNotEqual(revised["revision"], selected["revision"])
            self.assertFalse(run("start_trade", reviewed))
            self.assertEqual(start.call_count, 2)
            self.assertTrue(run("start_trade", {**expected, "expected_loop_revision": revised["revision"]}))
            self.assertIsNone(save_loop({"unexpected": []}))
            self.assertFalse(run("start_trade", {**expected, "expected_loop_revision": revised["revision"]}))

            me["trading"] = True
            self.assertFalse(run("start_trade", expected))
            self.assertEqual(start.call_count, 3)
            entry["actions"] = ["stop_trade"]
            self.plugin.get_profile.return_value = None
            self.assertTrue(run("stop_trade", {}))
            del me["trading"]
            self.assertTrue(run("stop_trade", {}))
            self.assertEqual(stop.call_count, 2)
            self.assertNotIn("trading", self.plugin.collect(me))

    def test_trace_uses_spawned_players_and_rechecks_visibility_at_dispatch(self):
        from uuid import uuid4

        target = {"server": "Legion", "name": "Blade"}
        live = self.plugin.get_character_data.return_value
        live.update(x=110, y=114, botting=True, tracing=False)
        party = {
            1: {"name": "Bard", "player_id": 401, "x": 112, "y": 115, "region": 12},
            2: {"name": "Unspawned", "player_id": 0, "x": 112, "y": 114},
            3: {"name": "Far", "player_id": 402, "x": 220, "y": 114},
            4: {"name": "Other instance", "player_id": 403, "x": 112, "y": 114, "region": 13},
            5: {"name": "Dead", "player_id": 404, "x": 112, "y": 114, "hp_percent": 0},
        }
        self.plugin.get_party.return_value = party
        config = {**self.config, "command_characters": [{**target, "actions": ["start_trace"]}]}
        scope = self.plugin.event_scope(config, "Legion", "Blade", 17)
        self.plugin.active_game_frame = (scope, int(time.time()))
        session = (scope, self.plugin.game_epoch)

        with patch.object(self.plugin.phBot, "start_trace", create=True, return_value=True) as start, \
             patch.object(self.plugin.phBot, "stop_trace", create=True, return_value=True) as stop, \
             patch.object(self.plugin.phBot, "get_players", create=True, return_value=None) as players, \
             patch.object(self.plugin.threading, "Thread") as ack:
            def dispatch(action, parameters, claimed=session):
                self.plugin.CONFIG.write_text(json.dumps(config))
                self.plugin.pending.put((config, target, {**target, "id": str(uuid4()), "action": action,
                    "expires": int(time.time()) + 30, "parameters": parameters, "_local_session": claimed}))
                self.plugin.handle_command()
                return ack.call_args.kwargs["args"][-1]

            self.assertEqual(self.plugin.trace_targets(config, live), (["Bard"], "party"))
            self.assertFalse(dispatch("start_trace", {"player": "Bard"}, (scope, self.plugin.game_epoch + 1)))
            self.assertFalse(dispatch("start_trace", {"player": "Unspawned"}))
            party[1]["player_id"] = 0
            self.assertFalse(dispatch("start_trace", {"player": "Bard"}))
            party[1]["player_id"] = 401
            live["dead"] = True
            self.assertFalse(dispatch("start_trace", {"player": "Bard"}))
            live["dead"] = False
            start.assert_not_called()
            players.return_value = {402: {"name": "Visitor", "items": ["private fixture"]},
                                    403: {"name": "Ghost", "dead": True}}
            self.assertEqual(self.plugin.trace_targets(config, live), (["Bard", "Visitor"], "nearby"))
            self.assertTrue(dispatch("start_trace", {"player": "Visitor"}))
            start.assert_called_once_with("Visitor")
            live["tracing"] = True
            report = self.plugin.collect(live)
            self.assertIs(report["tracing"], True)
            self.assertIs(report["botting"], True)
            self.assertNotIn("private fixture", json.dumps(report))
            self.plugin.stop_bot.assert_not_called()

            self.assertFalse(dispatch("stop_trace", {}))
            stop.assert_not_called()
            config["command_characters"][0]["actions"].append("stop_trace")
            self.assertFalse(dispatch("stop_trace", {"player": "Visitor"}))
            self.assertTrue(dispatch("stop_trace", {}))
            stop.assert_called_once_with()

            start.reset_mock()
            players.return_value = None
            live["region"] = (92 << 8) | 135
            self.plugin.get_party.return_value = None
            visible = {52: {"name": "Exact Native Name", "region": live["region"], "x": 115, "y": 115,
                            "_spawn_life_state": 1}}
            with patch.object(self.plugin.nearby_spawns, "snapshot", return_value=visible) as snapshot:
                self.assertEqual(self.plugin.trace_targets(config, live), (["Exact Native Name"], "spawns"))
                self.assertFalse(dispatch("start_trace", {"player": "exact native name"}))
                visible[52]["_spawn_life_state"] = 2
                self.assertFalse(dispatch("start_trace", {"player": "Exact Native Name"}))
                visible[52]["_spawn_life_state"] = 1
                self.assertTrue(dispatch("start_trace", {"player": "Exact Native Name"}))
                start.assert_called_once_with("Exact Native Name")
                visible.clear()
                self.assertEqual(self.plugin.trace_targets(config, live), ([], "spawns"))
                self.assertFalse(dispatch("start_trace", {"player": "Exact Native Name"}))
                snapshot.return_value = None
                self.assertEqual(self.plugin.trace_targets(config, live), (None, None))

    def test_native_routes_use_the_same_login_and_only_call_pathfinding(self):
        from uuid import uuid4

        target = {"server": "Legion", "name": "Blade"}
        config = {**self.config, "route_characters": [target]}
        self.plugin.CONFIG.write_text(json.dumps(config))
        scope = self.plugin.event_scope(config, "Legion", "Blade", 17)
        self.plugin.active_game_frame = (scope, int(time.time()))
        epoch = self.plugin.game_epoch
        clock = 0

        def calculate(mode, region=12, login=epoch, elapsed=5):
            nonlocal clock
            clock += elapsed
            job = {**target, "id": str(uuid4()), "mode": mode, "expires": int(time.time()) + 35,
                   "destination": {"region": region, "x": 8, "y": 22, "z": -1}}
            self.plugin.pending_route.put((config, target, (scope, login), job))
            with patch.object(self.plugin.threading, "Thread") as output, \
                 patch.object(self.plugin.time, "monotonic", return_value=clock):
                self.plugin.handle_route()
                return output.call_args.kwargs["args"][-2:]

        with patch.object(self.plugin.phBot, "generate_path", create=True, return_value=[(12, 4, 8), (8, 22)]) as walk, \
             patch.object(self.plugin.phBot, "generate_script", create=True, return_value=["walk,4,8,1", "wait,5000", "teleport,West,East", "walk,8,22,-1"]) as full:
            self.assertEqual(calculate("walking", login=epoch + 1), ("unavailable", None))
            self.assertEqual(calculate("walking", region=16), ("unavailable", None))
            walk.assert_not_called()
            self.assertEqual(calculate("walking"), ("ready", "walk,12,4,8,-1\nwalk,12,8,22,-1"))
            walk.assert_called_once_with(8, 22)
            self.assertEqual(calculate("allow_teleports", 16, elapsed=4), ("unavailable", None))
            full.assert_not_called()
            self.assertEqual(calculate("allow_teleports", 16)[0], "ready")
            full.assert_called_once_with(16, 8, 22, -1)
            full.return_value = ["walk,4,8,1", "start_bot"]
            self.assertEqual(calculate("allow_teleports"), ("unavailable", None))
            full.return_value = None
            self.assertEqual(calculate("allow_teleports"), ("no_path", None))
            walk.return_value = False
            self.assertEqual(calculate("walking"), ("unavailable", None))
            self.plugin.start_bot.assert_not_called()
            self.plugin.stop_bot.assert_not_called()

    def test_native_walking_crosses_outdoor_sections_with_consistent_coordinates(self):
        native = self.plugin.native_route_script
        origin = {"region": 25000, "x": 6527.9, "y": 1095}
        destination = {"region": 25001, "x": 6528, "y": 1095, "z": 0}
        job = {"mode": "walking", "destination": destination}
        with patch.object(self.plugin.phBot, "generate_path", create=True,
                          return_value=[(6527.9, 1095), (6528, 1095)]) as walk:
            self.assertEqual(native(job, {**origin, "x": 6528}), ("unavailable", None))
            self.assertEqual(native({**job, "destination": {**destination, "x": 6527.9}}, origin), ("unavailable", None))
            self.assertEqual(native({**job, "destination": {**destination, "region": 32769}}, origin), ("unavailable", None))
            walk.assert_not_called()
            self.assertEqual(native(job, origin), ("ready", "walk,6527.9,1095,0\nwalk,6528,1095,0"))
            walk.assert_called_once_with(6528, 1095)
            walk.return_value = [(32769, 6528, 1095)]
            self.assertEqual(native(job, origin), ("unavailable", None))
            walk.return_value = [(1_000_000, 1095)]
            self.assertEqual(native(job, origin), ("unavailable", None))
            walk.return_value = None
            self.assertEqual(native(job, origin), ("no_path", None))
            walk.return_value = [(-32767, -24247, -167)]
            cave = {"region": -32767, "x": -24248, "y": -166}
            cave_job = {"mode": "walking", "destination": {"region": 32769, "x": -24247, "y": -167, "z": 0}}
            self.assertEqual(native(cave_job, cave), ("ready", "walk,32769,-24247,-167,0"))
            self.assertEqual(native(job, cave), ("unavailable", None))

    def test_native_route_result_carries_the_position_used_for_pathfinding(self):
        from uuid import uuid4

        plugin = self.plugin
        target = {"server": "Legion", "name": "Blade"}
        config = {**self.config, "route_characters": [target]}
        plugin.CONFIG.write_text(json.dumps(config))
        scope = plugin.event_scope(config, "Legion", "Blade", 17)
        at = int(time.time())
        plugin.active_game_frame = (scope, at)
        plugin.live_measurements.sequence = 9
        login = plugin.game_session_id(plugin.game_epoch)
        origin = {"region": -32767, "x": -24376, "y": 2, "z": 2}
        job = {**target, "id": str(uuid4()), "mode": "walking", "expires": at + 35,
               "destination": {"region": 32769, "x": -24368, "y": 2, "z": 2}}
        plugin.pending_route.put((config, target, (scope, plugin.game_epoch), job))
        with patch.object(plugin.phBot, "get_position", create=True, return_value=origin), \
             patch.object(plugin.phBot, "generate_path", create=True, return_value=[(-32767, -24368, 2)]) as walk, \
             patch.object(plugin.threading, "Thread") as worker, \
             patch.object(plugin.time, "monotonic", return_value=10):
            plugin.handle_route()
            walk.assert_called_once_with(-24368, 2)
        result = worker.call_args.kwargs
        self.assertEqual(result["args"][-2:], ("ready", "walk,32769,-24368,2,2"))
        self.assertEqual(result["kwargs"]["origin"], {"game_session": login, "report_at": at, "sequence": 9,
                                                       "position": {**origin, "region": 32769}})
        with patch.object(plugin, "post") as send:
            result["target"](*result["args"], **result["kwargs"])
            self.assertEqual(send.call_args.args[1]["origin"], result["kwargs"]["origin"])

    def test_requested_radar_samples_only_the_confirmed_scope_and_native_login(self):
        plugin = self.plugin
        config = {**self.config, "radar_characters": [{"server": "Legion", "name": "Blade"}]}
        plugin.CONFIG.write_text(json.dumps(config))
        scope = plugin.event_scope(config, "Legion", "Blade", 17)
        at = int(time.time())
        target = {"server": "Legion", "name": "Blade", "at": at}
        session = (scope, plugin.game_epoch)
        radar = plugin.RadarPublisher()
        plugin.active_game_frame = plugin.last_confirmed_game_frame = (scope, at)
        client = MagicMock()
        response = client.open.return_value.__enter__.return_value
        response.status = 200
        response.read.return_value = json.dumps({"claim": at}).encode()
        plugin.get_party.return_value = {1: {"name": "Scout", "player_id": 12, "x": 6528, "y": 1095}}
        position = {"region": 25000, "x": 6527.9, "y": 1095, "z": 3}
        with patch.object(plugin, "publisher_client", return_value=client), \
             patch.object(plugin.threading, "Thread") as thread, \
             patch.object(plugin.phBot, "get_position", create=True, return_value=position), \
             patch.object(plugin.phBot, "get_npcs", create=True, return_value={}) as read:
            radar.tick(config, 200)
            poll = thread.call_args.kwargs
            self.assertEqual(poll["target"], radar.poll)
            poll["target"](*poll["args"])
            client.open.assert_called_once()
            request = client.open.call_args.args[0]
            self.assertEqual(request.full_url, "https://local.example/v1/map/radar/next")
            self.assertEqual(json.loads(request.data), target)
            self.assertEqual(request.get_header("Authorization"), "Bearer " + self.token)
            read.assert_not_called()
            radar.worker = None
            with patch.object(plugin, "gold_location_epoch", 5):
                radar.tick(config, 201)
            send = thread.call_args.kwargs
            self.assertEqual(send["target"], radar.send)
            self.assertEqual(send["args"][1]["claim"], at)
            self.assertEqual(send["args"][1]["observer"], position)
            self.assertEqual(send["args"][1]["location_epoch"], 5)
            self.assertEqual(send["args"][1]["layers"]["npcs"], [])
            self.assertEqual(send["args"][1]["layers"]["party"], [{"name": "Scout", "region": 25001, "x": 6528, "y": 1095}])
            read.assert_called_once()
            radar.worker = None
            radar.pending.put_nowait((config, target, (scope, plugin.game_epoch + 1), at))
            radar.tick(config, 202)
            read.assert_called_once()

    def test_route_fares_bind_exact_native_hops_and_keep_zero_and_unknown_distinct(self):
        config = self.root / "Config"
        data = self.root / "Data"
        config.mkdir()
        data.mkdir()
        filename = data / "Legion.db3"
        db = sqlite3.connect(filename)
        try:
            db.executescript("""
                CREATE TABLE teleport(id INTEGER, servername TEXT, name TEXT, destination INTEGER, gold INTEGER);
                INSERT INTO teleport VALUES
                    (1,'GATE_A','West',2,500),(1,'GATE_A','West',3,125),(1,'GATE_A','West',4,200),
                    (2,'GATE_B','East',1,0),
                    (3,'GATE_C','xxx',1,12),(3,'GATE_C','xxx',1,34),
                    (4,'GATE_D','South',0,0);
            """)
        finally:
            db.close()
        profile = {"teleport_catalogs": {"Legion": filename.name}}
        me = {"server": "Legion", "locale": self.plugin.VSRO}
        script = ("walk,7,8,0\nteleport,GATE_A,GATE_B\nwait,1000\n"
                  "teleport,East,GATE_A\nteleport,GATE_C,GATE_A\nteleport,GATE_A,GATE_C\n"
                  "teleport,GATE_A,GATE_B\nteleport,GATE_A,GATE_D\nwalk,30,25,0")
        ids = {("GATE_A", "GATE_B"): (1, 2), ("East", "GATE_A"): (2, 1),
               ("GATE_C", "GATE_A"): (3, 1), ("GATE_A", "GATE_C"): (1, 2),
               ("GATE_B", "GATE_A"): (2, 1), ("GATE_A", "East"): (1, 2),
               ("GATE_A", "GATE_D"): (1, 4), ("GATE_D", "GATE_A"): (4, 1)}
        with patch.object(self.plugin, "CONFIG", config / "Sroster.json"), \
             patch.object(self.plugin.phBot, "get_teleport_data", create=True,
                          side_effect=lambda a, b: ids.get((a, b))) as native:
            fares = self.plugin.route_teleport_fares(profile, me, script)
            self.assertEqual(fares, [
                {"gold": 500, "source_name": "West", "destination_name": "East", "reverse_gold": 0},
                {"gold": 0, "source_name": "East", "destination_name": "West", "reverse_gold": 500},
                None, None,
                {"gold": 500, "source_name": "West", "destination_name": "East", "reverse_gold": 0},
                {"gold": 200, "source_name": "West", "destination_name": "South"},
            ])
            self.assertEqual(native.call_count, 8)
            with patch.object(self.plugin, "post") as send:
                self.plugin.send_route(profile, {"server": "Legion", "name": "Blade"}, "fixture", "request",
                                       "ready", script, teleport_fares=fares)
            payload = send.call_args.args[1]
            self.assertEqual(payload["reverse_teleport_gold"], [0, 500, None, None, 0, None])
            self.assertTrue(all("reverse_gold" not in fare for fare in payload["teleport_fares"] if fare))
            self.assertIsNone(self.plugin.route_teleport_fares(profile, {**me, "locale": 18}, script))
            self.assertIsNone(self.plugin.route_teleport_fares(profile, {**me, "server": "Other"}, script))
            self.assertIsNone(self.plugin.route_teleport_fares(profile, me, "walk,1,2,3"))
            native.return_value = None
            native.side_effect = None
            self.assertIsNone(self.plugin.route_teleport_fares(profile, me, script))

    def test_report_reads_nearby_shop_stock_once_per_model_and_preserves_native_slots(self):
        me = self.plugin.get_character_data()
        me.update(region=12, x=20, y=30)
        npcs = {
            301: {"name": "Herbalist", "model": 13, "region": 12, "x": 23, "y": 30},
            300: {"name": "Herbalist", "model": 13, "region": 12, "x": 21, "y": 30},
            302: {"name": "Wrong region", "model": 28, "region": 13, "x": 20, "y": 30},
        }
        goods = {1: {5: {"model": 132, "name": "Potion", "other": "omit"}},
                 0: {2: {"model": 132, "name": "Potion"}, 3: {"model": 0, "name": "Unknown"}}}
        with patch.object(self.plugin.phBot, "get_npcs", create=True, return_value=npcs), \
             patch.object(self.plugin.phBot, "get_npc_goods", create=True, return_value=goods) as read:
            report = self.plugin.collect(me, {}, nearby={})
            read.assert_called_once_with(13)
            self.assertIn("gold_merchant", report)
            self.assertEqual(report["activity"]["town_shops"], {"limited": False, "shops": [
                {"model": 13, "name": "Herbalist", "items": [{"page": 0, "slot": 2, "model": 132, "name": "Potion"},
                    {"page": 1, "slot": 5, "model": 132, "name": "Potion"}]}
            ]})
        stock = self.plugin.town_shops(npcs, me, lambda model: {0: {
            i: {"name": "Potion", "model": 132} for i in range(120)
        }})
        self.assertTrue(stock["limited"])
        self.assertEqual(len(stock["shops"][0]["items"]), 96)
        self.assertIsNone(self.plugin.town_shops(None, me, lambda model: goods))

    def test_activity_projects_quest_flags_and_pets_from_the_same_inventory_read(self):
        me = self.plugin.get_character_data()
        with patch.object(self.plugin.phBot, "get_quests", create=True, return_value={
            1044: {"name": "Primer", "npc": [34, 34, 18, "bad"], "servername": "Q_TEST",
                   "completed": False, "objectives_completed": True, "unsafe": "omit"},
            1045: {"name": "", "servername": "Q_NEW", "objectives_completed": False},
            0: {"name": "Invalid"},
        }) as quests, patch.object(self.plugin.phBot, "get_npcs", create=True, return_value={
            500: {"model": 34, "name": "Quest manager"},
        }), patch.object(self.plugin.phBot, "get_pets", create=True, return_value={
            43182: {"type": "pick", "servername": "COS_P_TEST", "model": 30, "hp": 0, "mounted": False,
                    "items": [None, {"name": "Elixir", "quantity": 2}]},
            555: {"type": "fellow", "name": "Aster", "model": 10, "hp": 320, "hp_max": 450, "mounted": True},
        }) as pets:
            containers = {}
            report = self.plugin.collect(me, containers, nearby={})["activity"]
            pets.assert_called_once_with()
            self.assertEqual(report["quests"], [{"id": 1044, "name": "Primer", "code": "Q_TEST",
                "npcs": [{"model": 18, "name": None}, {"model": 34, "name": "Quest manager"}],
                "objectives_completed": True, "completed": False},
                {"id": 1045, "name": "Q_NEW", "code": "Q_NEW", "npcs": [],
                 "objectives_completed": False, "completed": None}])
            self.assertEqual([pet["kind"] for pet in report["pets"]], ["fellow", "pick"])
            self.assertEqual(report["pets"][0]["hp_max"], 450)
            self.assertIsNone(report["pets"][1]["hp"])
            self.assertNotIn("items", report["pets"][1])
            self.assertNotIn("43182", json.dumps(report))
            self.assertEqual(containers["pickup_pet"]["items"], [{"slot": 1, "name": "Elixir", "quantity": 2}])
            quests.return_value = {}
            pets.return_value = None
            self.assertEqual(self.plugin.collect(me, {})["activity"], {"quests": [], "pets": None})
            pets.return_value = {555: {"type": "fellow"}, 556: None}
            self.assertIsNone(self.plugin.collect(me, {})["activity"]["pets"])
            pets.return_value = {}
            self.assertEqual(self.plugin.collect(me, {})["activity"]["pets"], [])

    def test_large_quest_reports_preserve_the_normal_publisher_heartbeat(self):
        report = self.plugin.collect(self.plugin.get_character_data())
        report["activity"] = {"quests": [{"id": i, "name": "旅" * 200, "npcs": []} for i in range(1, 129)],
                              "pets": [{"kind": "pick", "model": 831, "code": "COS_P_TEST"}]}
        report["pet_model_names"] = [{"model": 831, "code": "COS_P_TEST", "name": "Sessiz maymun"}]
        opener = MagicMock()
        opener.open.return_value.__enter__.return_value.status = 204
        with patch.object(self.plugin.request, "build_opener", return_value=opener):
            self.plugin.send(self.config, report)
        body = opener.open.call_args.args[0].data
        self.assertLessEqual(len(body), 65536)
        payload = json.loads(body)
        self.assertEqual(payload["name"], report["name"])
        self.assertEqual(payload["activity"], {"quests": None, "pets": report["activity"]["pets"]})
        self.assertNotIn("pet_model_names", payload)

    def test_container_snapshots_distinguish_empty_unavailable_and_changed(self):
        with patch.object(self.plugin.phBot, "get_pets", create=True, return_value={
            5: {"type":"pick", "items":[None, {"name":"Elixir","quantity":3,"secret":"private"}]}
        }):
            captured = {}
            report = self.plugin.collect(self.plugin.get_character_data(), captured)
        self.assertEqual(captured["equipment"]["items"][0]["slot"], 6)
        self.assertEqual(captured["equipment"]["items"][0]["model"], 4108)
        self.assertEqual(captured["storage"]["items"], [{"slot": 0, "name": "Stored potion", "quantity": 1}])
        self.assertIsNone(captured["transport"])
        self.assertEqual(captured["pickup_pet"]["items"], [{"slot":1,"name":"Elixir","quantity":3}])
        with patch.object(self.plugin, "post") as post, patch.object(self.plugin.time, "monotonic", return_value=100) as clock:
            self.plugin.publish(self.config, report, captured)
            clock.return_value = 120
            self.plugin.publish(self.config, report, captured)
            changed = {**captured, "pickup_pet":None}
            clock.return_value = 140
            self.plugin.publish(self.config, report, changed)
            clock.return_value = 401
            self.plugin.publish(self.config, report, changed)
            uploads = [call for call in post.call_args_list if call.args[2:3] == ("containers",)]
            self.assertEqual([call.args[1]["containers"] for call in uploads],
                             [captured, {"pickup_pet":None}, changed])
            self.assertTrue(all(call.kwargs["expected_credential"] == hashlib.sha256(self.token.encode()).digest()
                                for call in uploads))

    def test_live_storage_sends_only_changed_native_contents_in_the_confirmed_scope(self):
        plugin = self.plugin
        publisher = plugin.LiveMeasurementPublisher()
        me = dict(plugin.get_character_data(), guild="Birch")
        scope = plugin.event_scope(self.config, me["server"], me["name"], me["account_id"])
        confirmed = scope, 100
        plugin.active_game_frame = plugin.last_confirmed_game_frame = confirmed
        plugin.game_loading = False
        session = plugin.game_session_id(plugin.game_epoch)
        self.assertIsNotNone(scope[-1])

        def thread(*, target, args, daemon):
            return SimpleNamespace(start=lambda: target(*args), is_alive=lambda: False)

        storage = plugin.phBot.get_storage.return_value
        guild = {"size": 2, "items": [None, {"name": "Willow", "quantity": 4}], "gold": 0}
        with patch.object(plugin, "post") as post, \
             patch.object(plugin.phBot, "get_storage", return_value=storage) as read_storage, \
             patch.object(plugin.phBot, "get_guild_storage", create=True, return_value=guild) as read_guild, \
             patch.object(plugin.threading, "Thread", side_effect=thread), \
             patch.object(plugin.time, "time", return_value=100) as clock:
            publisher.publish_storage(self.config, me, confirmed, session, 1)
            publisher.storage_frame = confirmed
            publisher.guild_name = "Birch"
            publisher.publish_storage(self.config, me, confirmed, session, 2)
            read_guild.assert_not_called()
            post.assert_not_called()

            clock.return_value = 101
            publisher.publish_storage(self.config, me, confirmed, session, 3)
            payload = post.call_args.args[1]
            self.assertEqual(payload["at"], 100)
            self.assertEqual(payload["storage_observation"], {"at": 101, "game_session": session, "guild": "Birch"})
            self.assertEqual(payload["containers"]["storage"]["items"][0]["name"], "Stored potion")
            self.assertEqual(payload["containers"]["storage"]["bank_gold"], 1000)
            self.assertEqual(payload["containers"]["guild"], {"size": 2, "items": [
                {"slot": 1, "name": "Willow", "quantity": 4}], "gold": 0, "observed": True})
            self.assertEqual(post.call_args.args[2:], ("containers", scope[-1]))

            clock.return_value = 102
            publisher.publish_storage(self.config, me, confirmed, session, 4)
            self.assertEqual(post.call_count, 1)
            read_storage.return_value = dict(storage, gold=0)
            clock.return_value = 104
            publisher.publish_storage(self.config, me, confirmed, session, 6)
            self.assertEqual(post.call_count, 2)
            self.assertEqual(post.call_args.args[1]["containers"]["storage"]["bank_gold"], 0)

            read_guild.reset_mock()
            clock.return_value = 107
            publisher.publish_storage(self.config, dict(me, guild="Other"), confirmed, session, 9)
            payload = post.call_args.args[1]
            self.assertEqual(set(payload["containers"]), {"storage"})
            self.assertIsNone(payload["storage_observation"]["guild"])
            read_guild.assert_not_called()

            plugin.game_epoch += 1
            publisher.send_storage(self.config, confirmed, plugin.game_epoch - 1, payload)
            self.assertEqual(post.call_count, 3)
            self.assertIsNone(publisher.last_storage)

    def test_personal_storage_requires_a_current_visit_to_show_empty_slots_and_zero_balance(self):
        plugin = self.plugin
        me = plugin.get_character_data()
        reader = plugin.phBot.get_storage

        def read(native, reporter=me):
            reader.return_value = native
            containers = {}
            report = plugin.collect(reporter, containers)
            return containers["storage"], report.get("bank_gold")

        def open_empty(capacity):
            plugin.handle_joymax(0x3047, bytes(8))
            plugin.handle_joymax(0x3049, bytes((capacity,)))
            plugin.handle_joymax(0x3049, b"\0")
            plugin.handle_joymax(0x3048, b"")

        empty = {"size": 4, "items": [None, {}, None, None], "gold": 0}
        with patch.object(plugin.phBot, "get_locale", return_value=plugin.VSRO, create=True) as locale:
            plugin.joined_game()
            self.assertIsNone(plugin.character_inventory.roll_state)
            self.assertEqual(read(empty), (None, None))
            self.assertEqual(read(dict(empty, items=[])), (None, None))
            # An interrupted or mismatched chest read is not qualifying evidence.
            plugin.handle_joymax(0x3047, bytes(8))
            plugin.handle_joymax(0x3049, b"\x04\0")
            plugin.teleported()
            plugin.handle_joymax(0x3048, b"")
            self.assertEqual(read(empty), (None, None))
            open_empty(5)
            self.assertEqual(read(empty), (None, None))
            open_empty(4)
            self.assertEqual(read(empty), ({"size": 4, "items": [], "bank_gold": 0}, 0))
            self.assertEqual(read(None), (None, None))
            self.assertEqual(read(dict(empty, items=[])), ({"size": 4, "items": [], "bank_gold": 0}, 0))
            self.assertEqual(read(dict(empty, items=[None])), (None, None))
            self.assertEqual(read(dict(empty, items=[None, {"model": 5}, None, None])), (None, None))
            self.assertEqual(read(empty, dict(me, account_id=18)), (None, None))
            self.assertEqual(read(empty), (None, None))

            # A populated API read can establish the visit without a packet mapping.
            locale.return_value = 18
            open_empty(4)
            self.assertEqual(read(empty), (None, None))
            full = dict(empty, items=[None, {"name": "Native potion", "quantity": 2}, None, None], gold=7)
            contents, balance = read(full)
            self.assertEqual(contents["items"], [{"slot": 1, "name": "Native potion", "quantity": 2}])
            self.assertEqual(contents["bank_gold"], 7)
            self.assertEqual(balance, 7)
            self.assertEqual(read(dict(empty, gold=None)), ({"size": 4, "items": [], "bank_gold": None}, None))
            self.assertEqual(read(empty), ({"size": 4, "items": [], "bank_gold": 0}, 0))
            plugin.disconnected()
            plugin.joined_game()
            self.assertEqual(read(empty), (None, None))

    def test_job_equipment_marks_only_a_confirmed_vsro_slot(self):
        slots = self.plugin.get_inventory.return_value["items"]
        me = self.plugin.get_character_data()
        with patch.object(self.plugin.phBot, "get_locale", create=True, return_value=self.plugin.VSRO) as locale, \
             patch.object(self.plugin.phBot, "get_item", create=True,
                          return_value={"tid1": 1, "tid2": 7, "level": 20}) as item:
            snapshots = {}
            self.plugin.collect(me, snapshots)
            self.assertIs(snapshots["equipment"]["job_slot_observed"], True)

            slots[8] = {"name": "Hunter suit", "servername": "ITEM_HUNTER_SUIT", "model": 31, "quantity": 1}
            slots[14] = {**slots[8], "name": "Spare suit"}
            report = self.plugin.collect(me, snapshots)
            self.assertIs(snapshots["equipment"]["job_slot_observed"], True)
            self.assertIn({"slot": 8, "name": "Hunter suit", "model": 31, "quantity": 1, "facts": {"level": 20}},
                          snapshots["equipment"]["items"])
            self.assertIsNone(snapshots["job_pouch"])
            self.assertEqual([row["slot"] for row in report["inventory"]], [13, 14])
            self.assertNotIn("job_slot_observed", report)

            item.return_value = {"tid1": 1, "tid2": 6}
            self.plugin.collect(me, snapshots)
            self.assertNotIn("job_slot_observed", snapshots["equipment"])
            self.assertNotIn("job_slot_observed", self.plugin.equipment_snapshot(slots[:9]))

            item.return_value = {"tid1": 1, "tid2": 7}
            locale.return_value = 23
            self.plugin.collect(me, snapshots)
            self.assertNotIn("job_slot_observed", snapshots["equipment"])
            self.assertIsNone(self.plugin.equipment_snapshot([]))

    def test_job_goods_keep_native_pouch_and_trade_transport_units_separate(self):
        silk = {"name": "Silk", "servername": "ITEM_ETC_TRADE_CH_01", "quantity": 24}
        leather = {"name": "Leather", "servername": "ITEM_ETC_TRADE_WC_01", "quantity": 11}
        feed = {"name": "Recovery kit", "servername": "ITEM_ETC_COS_HP_POTION_01", "quantity": 99}
        me = self.plugin.get_character_data()
        with patch.object(self.plugin.phBot, "get_job_pouch", create=True) as pouch, \
             patch.object(self.plugin.phBot, "get_pets", create=True) as pets:
            pouch.return_value = {"size": 3, "items": [None, {"name": "Job quest goods", "quantity": 5}, None]}
            pets.return_value = {
                1: {"type": "pick", "items": [silk]},
                2: {"type": "transport", "items": [silk, None, feed]},
                3: {"type": "transport", "items": [leather]},
            }
            containers = {}
            data = self.plugin.collect(me, containers)
            self.assertEqual(data["job_goods"], {"pouch_units": 5, "transport_units": 35})
            self.assertEqual(containers["job_pouch"]["items"], [{"slot": 1, "name": "Job quest goods", "quantity": 5}])
            pouch.assert_called_once_with()
            pets.assert_called_once_with()

            pouch.return_value = {"size": 3, "items": []}
            pets.return_value = {1: {"type": "transport", "items": [{"name": "Unidentified"}]}}
            self.assertEqual(self.plugin.collect(me, containers)["job_goods"], {"pouch_units": 0})
            self.assertEqual(containers["job_pouch"], {"size": 3, "items": []})

            pouch.return_value = {"size": 1, "items": [{"quantity": True}]}
            pets.return_value = {1: {"type": "pick", "items": [silk]}}
            self.assertEqual(self.plugin.collect(me, {})["job_goods"], {"transport_units": 0})

            pouch.return_value = {"size": 2, "items": [{"quantity": 2**53 - 1}, {"quantity": 1}]}
            pets.return_value = {1: {"type": "none"}}
            self.assertNotIn("job_goods", self.plugin.collect(me, {}))

            pouch.return_value = None
            pets.return_value = None
            self.assertNotIn("job_goods", self.plugin.collect(me, {}))

    def test_guild_stock_requires_evidence_for_this_login_and_guild(self):
        me = {**self.plugin.get_character_data(), "guild": "Birch"}
        empty = {"size": 2, "items": [None, None], "gold": 0}
        self.assertNotIn("observed", self.plugin.guild_container(me, empty))
        observed = self.plugin.guild_container(me, {**empty, "gold": 30})
        self.assertTrue(observed["observed"])
        self.assertEqual(observed["gold"], 30)
        self.assertTrue(self.plugin.guild_container(me, empty)["observed"])
        self.plugin.game_epoch += 1
        self.assertNotIn("observed", self.plugin.guild_container(me, empty))
        stocked = {"size": 2, "items": [{"name": "Oak", "quantity": 1}, None]}
        self.assertTrue(self.plugin.guild_container(me, stocked)["observed"])
        self.assertNotIn("gold", self.plugin.guild_container(me, stocked))
        self.assertNotIn("observed", self.plugin.guild_container({**me, "guild": "Oak"}, empty))
        self.assertNotIn("observed", self.plugin.guild_container(me, empty))
        self.assertIsNone(self.plugin.guild_container(me, None))

    def test_item_model_facts_are_reused_only_within_the_same_game_session(self):
        item = {"model": 4108, "name": "Dao"}
        with patch.object(self.plugin.phBot, "get_item", create=True, side_effect=[
            {"level": 30, "max_stack": 1, "cash_item": False, "unused": "private"},
            {"level": 48, "max_stack": 0, "cash_item": "false"},
        ]) as read:
            first = self.plugin.slot_item(6, item)
            self.assertEqual(first["facts"], {"level": 30, "max_stack": 1, "cash_item": False})
            self.assertEqual(self.plugin.slot_item(13, item)["facts"], first["facts"])
            self.plugin.joined_game()
            self.assertEqual(self.plugin.slot_item(13, item)["facts"], {"level": 48})
            self.assertEqual(read.call_count, 2)

    def test_item_catalog_joins_native_identity_in_bag_containers_and_drop_callbacks(self):
        config_dir = self.root / "Config"
        data_dir = self.root / "Data"
        config_dir.mkdir()
        data_dir.mkdir()
        config_path = config_dir / "Sroster.json"
        catalog_path = data_dir / "Legion.db3"
        config = {**self.config, "item_catalogs": {"Legion": catalog_path.name}}
        config_path.write_text(json.dumps(config))
        (config_dir / config["token_file"]).write_text(self.token)
        catalog = sqlite3.connect(catalog_path)
        combat = [0] * 43
        for index, value in {0: 15, 3: 18, 5: 25, 8: 31, 10: 306, 13: 366, 34: 62, 35: 76, 36: 6}.items():
            combat[index] = value
        weapon = ",".join(map(str, combat))
        try:
            catalog.executescript("""
                CREATE TABLE items(id INTEGER PRIMARY KEY, servername TEXT, rare BOOLEAN, tid1 INTEGER, tid2 INTEGER, combat TEXT);
                INSERT INTO items VALUES
                    (4108,'ITEM_CH_BLADE_10_A',1,1,6,NULL),(8,'ITEM_ETC_HP_POTION_01',0,3,3,NULL),
                    (72,'ITEM_MISMATCH',1,1,6,NULL),(99,'ITEM_INVALID',2,1,6,'invalid');
            """)
            catalog.execute("UPDATE items SET combat=? WHERE id IN (4108,72)", (weapon,))
            catalog.commit()
        finally:
            catalog.close()
        plugin = self.plugin
        me = plugin.get_character_data()
        slots = plugin.get_inventory.return_value["items"]
        slots[14] = {"model": 72, "name": "Different item", "servername": "ITEM_mismatch"}
        slots[15] = {"model": 99, "name": "Invalid flag", "servername": "ITEM_INVALID"}
        expected = {"level": 80, "rare": True, "base_stats": {
            "physical_attack": [15, 18], "magical_attack": [25, 31], "physical_reinforcement": [30.6, 36.6],
            "durability_capacity": [62, 76], "attack_distance": [0.6, 0.6],
        }}
        with patch.object(plugin, "CONFIG", config_path), \
             patch.object(plugin.phBot, "get_locale", create=True, return_value=plugin.VSRO) as locale, \
             patch.object(plugin.phBot, "get_item", create=True, return_value={
                 "name": "Dao", "servername": "ITEM_CH_BLADE_10_A", "level": 80,
             }):
            snapshots = {}
            bag = plugin.collect(me, snapshots, publisher_config=config)["inventory"]
            self.assertEqual([row["facts"] for row in bag], [
                {"level": 80, "rare": False}, {"level": 80}, {"level": 80},
            ])
            self.assertEqual(snapshots["equipment"]["items"][0]["facts"], expected)
            plugin.handle_event(6, "4108")
            event = plugin.event_buffer[-1][1]
            self.assertEqual(event["kind"], "drop")
            self.assertEqual(event["drop_item"], {"source": "equipment", "facts": expected})

            self.assertIsNone(plugin.read_item_catalog(config, "Other"))
            self.assertIsNone(plugin.read_item_catalog({"item_catalogs": {"Legion": "../Legion.db3"}}, "Legion"))
            locale.return_value = plugin.VSRO + 1
            self.assertIsNone(plugin.read_item_catalog(config, "Legion"))
            locale.return_value = plugin.VSRO
            catalog_path.unlink()
            self.assertIsNone(plugin.read_item_catalog(config, "Legion"))
            bag = plugin.collect(me, publisher_config=config)["inventory"]
            self.assertTrue(all(row["facts"] == {"level": 80} for row in bag))

    def test_equipment_base_stats_use_the_native_family_positions(self):
        stats = self.plugin.base_equipment_stats
        numbers = [0] * 43
        for index, value in {10: 42, 11: 52, 14: 71, 15: 87, 22: 2, 23: 2.5, 25: 3.2, 26: 4,
                             28: 6, 29: 8, 31: 10, 32: 20, 34: 46, 35: 56, 37: 0.2, 38: 0.3,
                             40: 0.4, 41: 0.5}.items():
            numbers[index] = value
        raw = ",".join(map(str, numbers))
        shield = {"physical_defense": [2, 2.5], "magical_defense": [3.2, 4], "parry_rate": [6, 8],
                  "physical_reinforcement": [4.2, 5.2], "magical_reinforcement": [7.1, 8.7],
                  "block_rate": [10, 20], "durability_capacity": [46, 56]}
        self.assertEqual(stats(4, raw), shield)
        self.assertEqual(stats(11, raw), {key: value for key, value in shield.items() if key != "block_rate"})
        self.assertEqual(stats(12, raw), {"physical_absorption": [0.2, 0.3], "magical_absorption": [0.4, 0.5]})
        self.assertEqual(stats(13, raw), {})
        self.assertEqual(stats(4, ",".join(["0"] * 43)), {})
        self.assertEqual(stats(4, raw.rsplit(",", 1)[0]), {})
        self.assertEqual(stats(4, raw.replace("2.5", "nan")), {})
        self.assertNotIn("physical_defense", stats(4, raw.replace("2.5", "1.5")))

    def test_native_equipment_values_use_independent_bounds_effective_plus_and_magic_options(self):
        plugin = self.plugin
        code = "ITEM_CH_BLADE_11_A"
        key = (731, code)
        native = {"name": "Blade", "servername": code, "tid1": 1, "tid2": 6}
        numbers = [0] * 43
        for column, value in {
            0: 100, 1: 131, 2: 200, 3: 231, 4: 8, 10: 100, 11: 110, 12: 200, 13: 220,
            18: 100, 19: 131, 20: 3, 21: 15, 34: 50, 35: 81,
        }.items():
            numbers[column] = value
        combat = {key: (6, ",".join(map(str, numbers)))}
        modifiers = {80: ("MATTR_DUR", 1, None), 1: ("MATTR_DEC_MAXDUR", -1, None), 92: ("MATTR_HR", 1, None)}
        quality = plugin.ItemQuality({}, {}, {}, {key: 1.5})
        catalog = plugin.ItemCatalog({}, {}, combat, quality, modifiers)
        variance = (31 << 30) | (16 << 20) | (31 << 5)
        record = (struct.pack("<IIBQIB", 0, 731, 3, variance, 27, 3)
                  + struct.pack("<6I", 80, 20, 1, 10, 92, 10)
                  + b"\x01\x00\x02\x01" + struct.pack("<BII", 0, 0, 2))
        with patch.object(plugin.phBot, "get_item", return_value=native, create=True):
            end, decoded = plugin.read_vsro_item_record(record, 0, character_data=True)
        self.assertEqual(end, len(record))
        self.assertEqual((decoded["plus"], decoded["effective_plus"], decoded["durability"]), (3, 5, 27))
        item = plugin.equipment_observation(decoded)
        for enhancement in (3, 5):
            self.assertTrue(plugin.CharacterInventory.matches_roll_item({"model": 731, "plus": enhancement, "quantity": 1}, item))
        self.assertEqual(plugin.equipment_instance_source(item, catalog)["stat_values"], {
            "physical_attack": [156, 256], "critical": [15, 15], "physical_reinforcement": [11, 22],
            "attack_rate": [117, 117], "durability_capacity": [55, 55],
        })
        without_increment = plugin.equipment_stat_values(item, catalog._replace(quality=None))
        self.assertNotIn("attack_rate", without_increment)
        self.assertEqual(without_increment["durability_capacity"], [55, 55])
        unknown_modifier = plugin.equipment_stat_values(item, catalog._replace(magic_modifiers={}))
        self.assertEqual(set(unknown_modifier), {"physical_attack", "critical", "physical_reinforcement"})
        self.assertEqual(plugin.equipment_stat_values(item._replace(variance=1 << 35), catalog), {})
        self.assertEqual(plugin.equipment_stat_values(item._replace(code="OTHER"), catalog), {})

    def test_native_defense_and_absorption_choose_their_own_rolls(self):
        plugin = self.plugin
        key = (731, "NATIVE_GEAR")
        numbers = [0] * 43
        for column, value in {22: 20, 23: 51, 24: 0.5, 31: 10, 32: 20, 37: 10, 38: 12, 39: 0.25}.items():
            numbers[column] = value
        raw = ",".join(map(str, numbers))
        item = plugin.RolledItem(731, 5, 1, (15 << 15) | (31 << 20), key[1], 0, (), 5)
        catalog = plugin.ItemCatalog({}, {}, {key: (1, raw)})
        self.assertEqual(plugin.equipment_stat_values(item, catalog), {"physical_defense": [37.5, 37.5]})
        shield = plugin.equipment_stat_values(item._replace(family=4), catalog._replace(combat={key: (4, raw)}))
        self.assertEqual(shield, {"physical_defense": [53.5, 53.5], "block_rate": [15, 15]})
        accessory = plugin.equipment_stat_values(item._replace(family=5, variance=31), catalog._replace(combat={key: (5, raw)}))
        self.assertEqual(accessory, {"physical_absorption": [13.3, 13.3]})

    def test_native_events_retry_without_retargeting_or_collecting_chat(self):
        with patch.object(self.plugin.phBot, "get_item", create=True, return_value={
            "name": "Test bow", "tid1": 1, "tid2": 6, "unused": "private", "level": 70, "cash_item": False,
        }):
            self.plugin.handle_event(5,"123")
            self.plugin.handle_event(4,"Test attacker")
            self.plugin.handle_event(1,"Fixture hunter")
            self.plugin.handle_event(2,"Fixture thief")
            self.plugin.handle_event(42,"ignored payload")
        report = self.plugin.collect(self.plugin.get_character_data())
        with patch.object(self.plugin,"post",side_effect=OSError) as post:
            self.plugin.publish_events(self.config,{**report,"name":"Another character"})
            post.assert_not_called()
            self.plugin.publish_events(self.config,report)
            first = post.call_args.args[1]["events"]
        with patch.object(self.plugin,"post") as post:
            self.plugin.publish_events(self.config,report)
            self.plugin.publish_events(self.config,report)
            post.assert_called_once()
            self.assertEqual(post.call_args.args[1]["events"],first)
        self.assertEqual([e["kind"] for e in first], ["rare_drop","attack","hunter","thief"])
        self.assertEqual(first[0]["amount"],123)
        self.assertEqual(first[0]["label"],"Test bow")
        self.assertEqual(first[0]["drop_item"], {"source":"equipment","tid1":1,"tid2":6,
                                               "facts":{"level":70,"cash_item":False}})
        with patch.object(self.plugin.phBot, "get_item", create=True, side_effect=ValueError):
            self.plugin.handle_event(6,"124")
        self.assertEqual(self.plugin.event_buffer[-1][1]["drop_item"], {"source":"equipment"})
        self.assertEqual(self.plugin.event_buffer[-1][1]["amount"], 124)

    def test_live_game_events_retry_against_the_latest_confirmed_report(self):
        plugin = self.plugin
        publisher = plugin.LiveGameEvents()
        report = plugin.collect(plugin.get_character_data())
        plugin.observe_game_frame(self.config, report)
        scope, at = plugin.active_game_frame
        plugin.handle_event(0, "Fixture unique")
        plugin.handle_event(5, "731")
        plugin.handle_event(7, "")
        plugin.handle_event(3, "50")
        plugin.handle_event(4, "Fixture attacker")
        plugin.handle_event(9, "Fixture GM")
        plugin.handle_event(1, "Fixture hunter")
        plugin.handle_event(2, "Fixture thief")
        plugin.handle_event(8, "")
        attempt = {"id": str(uuid4()), "at": at, "kind": "alchemy_attempt",
                   "alchemy_attempt": {"slot": plugin.BAG_START, "success": True}}
        plugin.buffer_event(scope, attempt)
        other_scope = plugin.event_scope(self.config, "Other", "Blade", scope[2])
        plugin.buffer_event(other_scope, {"id": "other", "at": at, "kind": "unique"})
        with patch.object(plugin.threading, "Thread") as thread, patch.object(plugin, "post") as post:
            thread.return_value.is_alive.return_value = False
            publisher.tick(self.config, 10)
            thread.assert_not_called()
            plugin.last_confirmed_game_frame = (scope, at)
            publisher.tick(dict(self.config, characters=[]), 10)
            publisher.tick(dict(self.config, endpoint="https://other.example/v1/report"), 10)
            thread.assert_not_called()

            publisher.tick(self.config, 10)
            pending = thread.call_args.kwargs
            first = pending["args"][-1]
            self.assertEqual([event["kind"] for event in first],
                             ["unique", "rare_drop", "death", "transport_death", "attack", "gm", "hunter", "thief", "alchemy"])
            self.assertEqual(first[0]["label"], "Fixture unique")
            self.assertEqual(first[1]["amount"], 731)
            self.assertEqual(first[5]["label"], "Fixture GM")
            self.assertNotIn("label", first[8])
            post.side_effect = plugin.error.HTTPError("", 409, "Stale report", None, None)
            pending["target"](*pending["args"])
            self.assertEqual(post.call_args.args[1]["at"], at)
            self.assertEqual(post.call_args.kwargs["expected_credential"], scope[-1])

            plugin.active_game_frame = (scope, at + 1)
            publisher.tick(self.config, 11)
            thread.assert_called_once()
            plugin.last_confirmed_game_frame = plugin.active_game_frame
            publisher.tick(self.config, 11)
            retry = thread.call_args.kwargs
            self.assertEqual(retry["args"][-1], first)
            post.side_effect = None
            retry["target"](*retry["args"])
            self.assertEqual(post.call_args.args[1]["at"], at + 1)
            self.assertEqual(post.call_args.args[1]["events"], first)
            self.assertEqual(post.call_count, 2)
            publisher.tick(self.config, 12)
            self.assertEqual(thread.call_count, 2)
            self.assertEqual([event["id"] for _, event, _ in plugin.event_buffer if event["kind"] == "unique"], ["other"])
            plugin.publish_events(self.config, dict(report, at=at + 1), scope)
            self.assertEqual(post.call_args.args[1]["events"], [attempt])

    def test_a_successful_live_event_batch_does_not_delay_the_next_one(self):
        plugin = self.plugin
        publisher = plugin.live_game_events
        report = plugin.collect(plugin.get_character_data())
        plugin.observe_game_frame(self.config, report)
        plugin.last_confirmed_game_frame = plugin.active_game_frame
        plugin.handle_event(0, "First fixture unique")
        with patch.object(plugin.threading, "Thread") as thread, patch.object(plugin, "post"):
            thread.return_value.is_alive.return_value = False
            publisher.tick(self.config, 10)
            first = thread.call_args.kwargs
            first["target"](*first["args"])
            plugin.handle_event(0, "Second fixture unique")
            publisher.tick(self.config, 10.5)
            self.assertEqual(thread.call_count, 2)
            self.assertEqual([event["label"] for event in thread.call_args.kwargs["args"][-1]],
                             ["Second fixture unique"])

    def test_alchemy_attempts_upload_live_with_the_confirmed_login_and_keep_heartbeat_fallback(self):
        plugin = self.plugin
        publisher = plugin.live_game_events
        config = dict(self.config, alchemy_stone_characters=self.config["characters"])
        plugin.CONFIG.write_text(json.dumps(config))
        slots = plugin.get_inventory.return_value["items"]
        slots[14] = {"model": 100, "name": "Native Blade", "plus": 4}
        report = plugin.collect(plugin.get_character_data())
        plugin.observe_game_frame(config, report)
        scope, at = plugin.active_game_frame
        plugin.last_confirmed_game_frame = plugin.active_game_frame
        plugin.alchemy_update(14, True, 4)
        elixir = plugin.event_buffer[-1][1]
        self.assertEqual(elixir["alchemy_session"], report["game_session"])
        self.assertEqual(elixir["alchemy_attempt"], {"slot": 14, "success": True, "model": 100})
        stone = {**plugin.connection_event("alchemy_attempt"), "alchemy_session": report["game_session"],
                 "alchemy_attempt": {"slot": 14, "success": False, "model": 100,
                                     "stone": {"kind": "magic", "model": 200, "name": "Native Stone"}}}
        retired = dict(stone, id=str(uuid4()), alchemy_session=plugin.game_session_id(plugin.game_epoch - 1))
        plugin.buffer_event(scope, stone)
        plugin.buffer_event(scope, retired)

        with patch.object(plugin.threading, "Thread") as thread, patch.object(plugin, "post") as post:
            thread.return_value.is_alive.return_value = False
            publisher.tick(config, 10)
            thread.assert_not_called()
            post.side_effect = OSError
            plugin.publish_events(config, report, scope)
            self.assertEqual(post.call_args.args[1]["events"], [elixir, stone])

            publisher.alchemy_frame = plugin.active_game_frame
            publisher.tick(dict(config, alchemy_stone_characters=[]), 10)
            self.assertEqual(thread.call_args.kwargs["args"][-1], [elixir])
            publisher.tick(config, 11)
            pending = thread.call_args.kwargs
            self.assertEqual(pending["args"][-1], [elixir, stone])
            pending["target"](*pending["args"])
            self.assertEqual(post.call_args.args[1]["at"], at)

            newer = dict(report, at=at + 1)
            plugin.observe_game_frame(config, newer)
            post.side_effect = None
            pending["target"](*pending["args"])
            self.assertEqual(post.call_count, 2)
            plugin.last_confirmed_game_frame = plugin.active_game_frame
            publisher.alchemy_frame = plugin.active_game_frame
            publisher.tick(config, 12)
            pending = thread.call_args.kwargs
            pending["target"](*pending["args"])
            self.assertEqual(post.call_args.args[1]["at"], at + 1)
            self.assertEqual(post.call_args.args[1]["events"], [elixir, stone])
            self.assertEqual([event for _, event, _ in plugin.event_buffer], [retired])

    def test_live_scoped_events_require_enabled_confirmed_report_and_current_login(self):
        plugin = self.plugin
        publisher = plugin.LiveGameEvents()
        characters = self.config["characters"]
        config = dict(self.config, item_watch_characters=characters, party_loot_characters=characters,
                      message_alert_characters=characters)
        plugin.CONFIG.write_text(json.dumps(config))
        plugin.get_character_data.return_value["locale"] = plugin.VSRO
        report = plugin.collect(plugin.get_character_data())
        report.update(item_watch_observation=True, party_loot_observation=True, message_alerts=True)
        plugin.observe_game_frame(config, report)
        frame = plugin.active_game_frame
        scope, at = frame
        login = report["game_session"]
        session = scope, plugin.game_epoch
        plugin.last_confirmed_game_frame = frame

        plugin.record_item_acquisition(session, "item_pickup", 731, "Native elixir")
        plugin.record_item_acquisition(session, "item_purchase", 738, "Native scroll")
        plugin.record_item_acquisition(session, "item_trade", 737, "Native material")
        party = dict(plugin.connection_event("party_loot"), party_loot_session=login,
                     amount=731, label="Native elixir", party_loot={"recipient": "Bard"})
        plugin.buffer_event(scope, party)
        plugin.handle_chat(2, "Fixture sender", "Fixture private body")
        plugin.handle_chat(3, "Fixture GM", "Fixture GM body")
        expected = [event for _, event, _ in plugin.event_buffer]
        self.assertEqual([event["kind"] for event in expected],
                         ["item_pickup", "item_purchase", "item_trade", "party_loot", "private_message", "gm_message"])
        for arrival in expected[-2:]:
            self.assertEqual(set(arrival), {"id", "at", "kind", "message_session"})
        plugin.record_item_acquisition((scope, plugin.game_epoch - 1), "item_purchase", 739, "Retired login")
        expired = dict(plugin.connection_event("private_message"), at=at - 601, message_session=login)
        plugin.buffer_event(scope, expired)
        other = plugin.event_scope(config, "Other", "Blade", scope[2])
        plugin.record_item_acquisition((other, plugin.game_epoch), "item_pickup", 731, "Different reporter")

        with patch.object(plugin.threading, "Thread") as thread, patch.object(plugin, "post") as post:
            thread.return_value.is_alive.return_value = False
            publisher.tick(config, 10)
            publisher.accept_report(frame, dict(report, item_watch_observation=False, party_loot_observation=False,
                                                message_alerts=False))
            publisher.tick(config, 10)
            publisher.accept_report(frame, report)
            muted = dict(config, item_watch_characters=[], message_alert_characters=[])
            muted.pop("party_loot_characters")  # The witness requires an explicit allowlist.
            publisher.tick(muted, 10)
            thread.assert_not_called()

            publisher.tick(config, 10)
            pending = thread.call_args.kwargs
            self.assertEqual(pending["args"][-1], expected)
            post.side_effect = OSError
            pending["target"](*pending["args"])
            self.assertEqual(post.call_args.args[1]["at"], at)
            self.assertEqual(post.call_args.kwargs["expected_credential"], scope[-1])

            newer = dict(report, at=at + 1)
            plugin.observe_game_frame(config, newer)
            publisher.tick(config, 11)
            thread.assert_called_once()
            plugin.last_confirmed_game_frame = plugin.active_game_frame
            publisher.accept_report(plugin.active_game_frame, newer)
            publisher.tick(config, 11)
            pending = thread.call_args.kwargs
            post.side_effect = None
            pending["target"](*pending["args"])
            self.assertEqual(post.call_args.args[1]["at"], at + 1)
            self.assertEqual(post.call_args.args[1]["events"], expected)
            publisher.tick(config, 12)
            self.assertEqual(thread.call_count, 2)
            self.assertEqual(post.call_count, 2)

    def test_live_level_up_requires_receiver_support_and_the_captured_login(self):
        plugin = self.plugin
        publisher = plugin.live_game_events
        report = plugin.collect(plugin.get_character_data())
        plugin.observe_game_frame(self.config, report)
        scope, at = plugin.active_game_frame
        plugin.last_confirmed_game_frame = plugin.active_game_frame
        plugin.handle_event(10, "115")
        self.assertFalse(plugin.event_buffer)

        publisher.level_frame = plugin.active_game_frame
        plugin.handle_event(10, "too high")
        plugin.handle_event(10, "256")
        self.assertFalse(plugin.event_buffer)
        plugin.handle_event(10, "115")
        event = plugin.event_buffer[0][1]
        self.assertEqual(event["kind"], "level_up")
        self.assertEqual(event["amount"], 115)
        self.assertEqual(event["level_session"], report["game_session"])
        self.assertNotIn("label", event)

        with patch.object(plugin.threading, "Thread") as thread, patch.object(plugin, "post") as post:
            thread.return_value.is_alive.return_value = False
            publisher.tick(self.config, 10)
            pending = thread.call_args.kwargs
            self.assertEqual(pending["args"][-1], [event])
            post.side_effect = OSError
            pending["target"](*pending["args"])
            self.assertEqual(plugin.event_buffer[0][1], event)

            post.side_effect = None
            newer = dict(report, at=at + 1, level=115)
            plugin.last_confirmed_game_frame = plugin.active_game_frame = (scope, newer["at"])
            publisher.level_frame = None
            plugin.publish_events(self.config, newer, scope)
            self.assertEqual(post.call_count, 1)
            publisher.level_frame = plugin.active_game_frame
            plugin.publish_events(self.config, newer, scope)
            self.assertEqual(post.call_args.args[1]["events"], [event])

            plugin.handle_event(10, "116")
            publisher.tick(self.config, 12)
            pending = thread.call_args.kwargs
            plugin.joined_game()
            pending["target"](*pending["args"])
            plugin.game_loading = False
            relog = dict(newer, at=at + 2, game_session=plugin.game_session_id(plugin.game_epoch))
            plugin.last_confirmed_game_frame = plugin.active_game_frame = (scope, relog["at"])
            publisher.level_frame = plugin.active_game_frame
            plugin.publish_events(self.config, relog, scope)
            publisher.tick(self.config, 14)
            self.assertEqual(post.call_count, 2)
            self.assertEqual(thread.call_count, 2)

    def test_live_stall_sales_require_the_capable_confirmed_report_and_exact_login(self):
        plugin = self.plugin
        publisher = plugin.LiveGameEvents()
        report = plugin.collect(plugin.get_character_data())
        plugin.observe_game_frame(self.config, report)
        scope, at = plugin.active_game_frame
        plugin.last_confirmed_game_frame = (scope, at)
        session = plugin.game_session_id(plugin.game_epoch)
        receipt = {"id": str(uuid4()), "at": at, "kind": "stall_sale", "sale_session": session,
                   "balance_from_at": at, "stall_sale": {"slot": 2, "buyer": "Fixture", "listing": None}}
        old = {**receipt, "id": str(uuid4()), "sale_session": "a" * 32}
        plugin.buffer_event(scope, old)
        plugin.buffer_event(scope, receipt)

        with patch.object(plugin.threading, "Thread") as thread, patch.object(plugin, "post") as post:
            publisher.tick(self.config, 10)
            thread.assert_not_called()
            publisher.stall_sale_frame = plugin.last_confirmed_game_frame
            publisher.tick(self.config, 11)
            pending = thread.call_args.kwargs
            self.assertEqual(pending["args"][-1], [receipt])
            pending["target"](*pending["args"])
            self.assertEqual(post.call_args.args[1]["events"], [receipt])
            self.assertEqual([event for _, event, _ in plugin.event_buffer], [old])

    def test_live_drop_waits_for_pickup_correlation_and_rechecks_login_before_send(self):
        plugin = self.plugin
        publisher = plugin.LiveGameEvents()
        plugin.get_character_data.return_value["locale"] = plugin.VSRO
        report = plugin.collect(plugin.get_character_data())
        plugin.observe_game_frame(self.config, report)
        plugin.last_confirmed_game_frame = plugin.active_game_frame
        scope, _ = plugin.active_game_frame
        session = (scope, plugin.game_epoch)
        with patch.object(plugin.phBot, "get_item", create=True, return_value={"name": "Fixture bow", "tid1": 1, "tid2": 6}), \
             patch.object(plugin.time, "monotonic", return_value=10) as clock, \
             patch.object(plugin.threading, "Thread") as thread, patch.object(plugin, "post") as post:
            plugin.handle_event(6, "731")
            plugin.drop_pickups.observe(session, 731, pickup={"blue_options": 2})
            publisher.tick(self.config, clock.return_value)
            thread.assert_not_called()
            clock.return_value += plugin.DROP_PICKUP_QUIET_SECONDS
            plugin.drop_pickups.flush(session)
            publisher.tick(self.config, clock.return_value)
            pending = thread.call_args.kwargs
            drop = pending["args"][-1][0]
            self.assertEqual(drop["label"], "Fixture bow")
            self.assertEqual(drop["drop_pickup"], {"session": plugin.game_session_id(session[1]), "blue_options": 2})
            plugin.joined_game()
            pending["target"](*pending["args"])
            post.assert_not_called()
            self.assertEqual(plugin.event_buffer[0][1], drop)

    def test_session_event_counts_cover_native_callbacks_and_reset_on_scope_change(self):
        plugin = self.plugin
        me = plugin.get_character_data.return_value
        first = plugin.collect(me)
        plugin.observe_game_frame(self.config, first)
        zero = {"started_at": first["at"], "deaths": 0, "drops": 0, "rare_drops": 0}

        plugin.handle_event(7, "")
        plugin.handle_event(6, "123")
        plugin.handle_event(5, "456")
        plugin.handle_event(6, "invalid model")
        plugin.handle_event(4, "Nearby fixture")
        self.assertEqual(first["session_events"], zero)

        plugin.teleported()
        plugin.joined_game()
        second = plugin.collect(me)
        plugin.observe_game_frame(self.config, second)
        self.assertEqual(second["session_events"], dict(zero, deaths=1, drops=2, rare_drops=1))

        me["account_id"] = 22
        third = plugin.collect(me)
        plugin.observe_game_frame(self.config, third)
        self.assertEqual(third["session_events"], dict(zero, started_at=third["at"]))

    def test_session_rare_count_uses_the_callback_or_exact_native_model(self):
        plugin = self.plugin
        native = {
            731: {"name": "Same name", "code": "MODEL_731", "tid1": 1, "tid2": 6},
            732: {"name": "Same name", "code": "OTHER_732", "tid1": 1, "tid2": 6},
        }
        catalog = plugin.ItemCatalog({(731, "MODEL_731"): True, (732, "MODEL_732"): True}, {}, {})
        with patch.object(plugin, "item_model", side_effect=native.get), \
             patch.object(plugin, "read_item_catalog", return_value=catalog):
            plugin.handle_event(6, "731")
            plugin.handle_event(6, "732")
            plugin.handle_event(5, "732")
        self.assertEqual(plugin.session_events["drops"], 3)
        self.assertEqual(plugin.session_events["rare_drops"], 2)
        first, second, third = [event for _, event, _ in plugin.event_buffer]
        self.assertEqual(first["kind"], "drop")
        self.assertTrue(first["drop_item"]["facts"]["rare"])
        self.assertNotIn("facts", second["drop_item"])
        self.assertEqual(third["kind"], "rare_drop")

    def test_map_events_snapshot_the_reporter_at_the_callback(self):
        me = self.plugin.get_character_data.return_value
        names = {32775: "Native cave", 25000: "\n"}
        positions = [{"region": -32761, "x": -540.25, "y": 13, "z": 0}, None, None, None]
        with patch.object(self.plugin.phBot, "get_zone_name", side_effect=names.get) as find_zone, \
                patch.object(self.plugin.phBot, "get_position", side_effect=positions, create=True):
            me.update(region=-32761, x=-542.5, y=14)
            self.plugin.handle_event(7, "")
            me.update(region=25000, x=10, y=20)
            self.plugin.handle_event(6, "123")
            self.plugin.handle_event(5, "456")
            self.plugin.handle_event(4, "Nearby fixture")
            me.update(x=float("nan"))
            self.plugin.handle_event(7, "")
        self.assertEqual([call.args for call in find_zone.call_args_list], [(-32761,), (32775,), (25000,), (25000,)])
        me.update(region=25001, x=500, y=100)
        report = self.plugin.collect(me)
        with patch.object(self.plugin, "post") as post:
            self.plugin.publish_events(self.config, report)
            sent = post.call_args.args[1]["events"]
        self.assertEqual([event["kind"] for event in sent], ["death", "drop", "rare_drop", "attack", "death"])
        self.assertEqual(sent[0]["position"], {"region": 32775, "x": -540.25, "y": 13})
        self.assertEqual(sent[0]["position_z"], 0)
        self.assertEqual(sent[0]["position_zone"], "Native cave")
        self.assertTrue(all("position_zone" not in event for event in sent[1:]))
        self.assertTrue(all("position_z" not in event for event in sent[1:]))
        self.assertEqual(sent[1]["position"], {"region": 25000, "x": 10, "y": 20})
        self.assertEqual(sent[2]["position"], sent[1]["position"])
        self.assertNotIn("position", sent[3])
        self.assertNotIn("position", sent[4])

    def test_disconnect_upload_can_retry_during_a_busy_full_report_and_native_work(self):
        plugin = self.plugin
        publisher = plugin.live_game_events
        report = plugin.collect(plugin.get_character_data())
        plugin.observe_game_frame(self.config, report)
        scope, attempted_at = plugin.active_game_frame
        confirmed_at = attempted_at - 20
        plugin.last_confirmed_game_frame = (scope, confirmed_at)
        plugin.active_config = self.config
        plugin.worker = MagicMock()
        plugin.worker.is_alive.return_value = True
        publisher.worker = MagicMock()
        publisher.worker.is_alive.return_value = True
        plugin.disconnected()
        plugin.disconnected()
        event = plugin.event_buffer[0][1]
        self.assertTrue(plugin.game_loading)
        self.assertEqual(len(plugin.event_buffer), 1)
        self.assertEqual(event["disconnect_session"], report["game_session"])

        with patch.object(plugin.profile_writer, "tick", return_value=True), \
             patch.object(plugin.time, "monotonic", return_value=10) as clock, \
             patch.object(plugin.threading, "Thread") as thread, patch.object(plugin, "post") as post:
            publisher.tick_disconnects(dict(self.config, characters=[]), 10)
            publisher.tick_disconnects(dict(self.config, endpoint="https://other.example/v1/report"), 10)
            publisher.tick_disconnects(dict(self.config, token_file=None), 10)
            thread.assert_not_called()
            plugin.event_loop()
            thread.assert_called_once()
            self.assertIsNot(publisher.disconnect_worker, plugin.worker)
            self.assertIsNot(publisher.disconnect_worker, publisher.worker)
            pending = thread.call_args.kwargs
            self.assertEqual(pending["args"], (self.config,))
            post.side_effect = [plugin.error.HTTPError("", 409, "Report not accepted", None, None), OSError]
            pending["target"](*pending["args"])
            self.assertEqual([call.args[1]["at"] for call in post.call_args_list], [attempted_at, confirmed_at])
            self.assertTrue(all(call.args[1]["events"] == [event] and call.kwargs["expected_credential"] == scope[-1]
                                for call in post.call_args_list))

            clock.return_value = 10.5
            thread.return_value.is_alive.return_value = False
            plugin.event_loop()
            thread.assert_called_once()
            clock.return_value = 11
            plugin.event_loop()
            thread.return_value.is_alive.return_value = True
            clock.return_value = 12
            plugin.event_loop()
            self.assertEqual(thread.call_count, 2)
            pending = thread.call_args.kwargs
            post.side_effect = [plugin.error.HTTPError("", 409, "Report not accepted", None, None), None]
            pending["target"](*pending["args"])
            self.assertEqual(post.call_args.args[1], {"server": "Legion", "name": "Blade", "at": confirmed_at, "events": [event]})
            self.assertFalse(plugin.event_buffer)
            thread.return_value.is_alive.return_value = False
            plugin.event_loop()
            self.assertEqual(thread.call_count, 2)

    def test_disconnect_retries_offline_and_recovery_requires_the_same_selected_identity(self):
        plugin = self.plugin
        report = plugin.collect(plugin.get_character_data())
        plugin.observe_game_frame(self.config, report)
        plugin.get_character_data.return_value = None
        plugin.disconnected()
        plugin.disconnected()
        plugin.connected()
        plugin.disconnected()
        with patch.object(plugin, "post", side_effect=OSError) as post:
            plugin.publish_events({**self.config, "characters":[]})
            post.assert_not_called()
            plugin.publish_events(self.config)
            first = post.call_args.args[1]
            self.assertEqual(first["at"], report["at"])
            self.assertEqual([e["kind"] for e in first["events"]], ["game_disconnect"])
        with patch.object(plugin, "post") as post:
            plugin.publish_events(self.config)
            self.assertEqual(post.call_args.args[1], first)
            plugin.connected()
            plugin.joined_game()
            plugin.publish_events(self.config)
            post.assert_called_once()
            report = dict(report, at=report["at"] + 1, game_session=plugin.game_session_id(plugin.game_epoch))
            plugin.observe_game_frame(self.config, report)
            plugin.observe_game_frame(self.config, report)
            plugin.publish_events(self.config, report)
            events = post.call_args.args[1]["events"]
            self.assertEqual([e["kind"] for e in events], ["back_in_game"])
            self.assertEqual(events[0]["reconnect_session"], report["game_session"])
            plugin.disconnected()
            plugin.connected()
            plugin.joined_game()
            other = {**report, "game_account_id":123}
            plugin.observe_game_frame(self.config, other)
            plugin.publish_events(self.config, other)
            self.assertEqual([e["kind"] for e in post.call_args.args[1]["events"]], ["game_disconnect"])
            self.assertEqual(post.call_count,3)
        self.assertFalse(plugin.event_buffer)

    def test_a_buffered_recovery_can_retry_only_with_the_login_that_produced_it(self):
        plugin = self.plugin
        me = plugin.get_character_data()
        initial = plugin.collect(me)
        plugin.observe_game_frame(self.config, initial)

        def rejoin(at):
            plugin.disconnected()
            plugin.connected()
            plugin.joined_game()
            report = dict(plugin.collect(me), at=at)
            plugin.observe_game_frame(self.config, report)
            return report

        first = rejoin(initial["at"] + 1)
        with patch.object(plugin, "post", side_effect=OSError) as post:
            plugin.publish_events(self.config, first)
            first_event = next(e for e in post.call_args.args[1]["events"] if e["kind"] == "back_in_game")
            self.assertEqual(first_event["reconnect_session"], first["game_session"])
        second = rejoin(first["at"] + 1)
        current = plugin.active_game_frame
        with patch.object(plugin, "post") as post:
            plugin.publish_events(self.config, second)
            recovered = [e for e in post.call_args.args[1]["events"] if e["kind"] == "back_in_game"]
            self.assertEqual(len(recovered), 1)
            self.assertEqual(recovered[0]["reconnect_session"], second["game_session"])
            self.assertNotEqual(recovered[0]["id"], first_event["id"])
        self.assertFalse(plugin.live_game_events.allows_live_event(
            self.config, first_event, current, second["game_session"], {},
        ))
        self.assertTrue(plugin.live_game_events.allows_live_event(
            self.config, recovered[0], current, second["game_session"], {},
        ))
