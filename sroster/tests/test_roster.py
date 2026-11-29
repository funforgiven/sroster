from datetime import UTC, datetime, timedelta
from unittest.mock import patch

from django.test import Client, TestCase

from sroster.models import Character, Installation, Player
from sroster.roster import digest


class RosterTests(TestCase):
    def setUp(self):
        self.now = datetime(2026, 11, 30, tzinfo=UTC)
        self.owner = self.player("owner")
        self.friend = self.player("friend")
        self.browser = self.sign_in(self.owner)
        self.friend_browser = self.sign_in(self.friend)
        response = self.browser.post("/installations", {"name": "Test PC"})
        self.assertEqual(response.status_code, 201)
        self.token = response.context["token"]
        self.plugin = Client(enforce_csrf_checks=True)

    def player(self, name):
        return Player.objects.create(issuer="https://issuer.example", subject=name, display_name=name)

    def sign_in(self, player):
        client = Client()
        session = client.session
        session["player_id"] = player.pk
        session.save()
        return client

    def post(self, seconds=0, token=None, **changes):
        report = {"version": 1, "server": "Legion", "name": "Blade",
                  "level": 50, "at": int(self.now.timestamp()) + seconds, "xp": 80, "max_xp": 100, **changes}
        with patch("sroster.roster.current_time", return_value=self.now + timedelta(seconds=seconds)):
            return self.plugin.post("/v1/report", report, content_type="application/json",
                                    headers={"Authorization": "Bearer " + (token or self.token)})

    def members(self, seconds=0, client=None):
        with patch("sroster.roster.current_time", return_value=self.now + timedelta(seconds=seconds)):
            return (client or self.browser).get("/api/party").json()["members"]

    def test_isolation_idempotence_and_field_filtering(self):
        self.assertEqual(self.post(account="secret fixture").status_code, 204)
        self.assertEqual(self.post(10, at=int(self.now.timestamp()), level=51).status_code, 204)
        self.assertEqual(self.post(-1).status_code, 409)
        self.assertEqual(self.post(server="Other").status_code, 204)
        rows = self.members()
        self.assertEqual(len(rows), 2)
        self.assertEqual(rows[0]["level"], 50)
        self.assertNotIn("account", rows[0])
        self.assertEqual(self.members(client=self.friend_browser), [])
        other_token = self.friend_browser.post("/installations", {"name": "Second PC"}).context["token"]
        self.assertEqual(self.post(token=other_token, level=42).status_code, 204)
        self.assertEqual(self.members(client=self.friend_browser)[0]["level"], 42)
        self.assertEqual(len(self.members()), 2)

    def test_xp_rollover_staleness_and_retention(self):
        self.post()
        self.post(60, level=51, xp=15)
        self.assertEqual(self.members(60)[0]["xp_rate"], 35)
        self.assertTrue(self.members(150)[0]["online"])
        self.assertFalse(self.members(151)[0]["online"])
        self.post(170, level=51, xp=45)
        self.assertNotIn("xp_rate", self.members(170)[0])
        self.assertEqual(self.members(170 + 86401), [])

    def test_credentials_and_revocation(self):
        install = Installation.objects.get()
        self.assertEqual(install.credential_digest, digest(self.token))
        self.assertNotContains(self.browser.get("/"), self.token)
        self.assertEqual(self.plugin.get("/api/party").status_code, 401)
        self.assertEqual(self.browser.post("/v1/report", {}, content_type="application/json").status_code, 401)
        revoke = f"/installations/{install.pk}/revoke"
        self.assertEqual(self.friend_browser.post(revoke).status_code, 404)
        self.assertEqual(self.post().status_code, 204)
        self.assertEqual(self.browser.post(revoke).status_code, 302)
        self.assertEqual(self.post(20).status_code, 401)
        self.assertEqual(self.browser.post(revoke).status_code, 302)

    def test_invalid_input_leaves_character_state_untouched(self):
        for fields in ({"level": True}, {"version": True}, {"at": 2}, {"name": ""}, {"name": "\ud800"}):
            with self.subTest(fields=fields):
                self.assertEqual(self.post(**fields).status_code, 400)
        oversized = self.plugin.post("/v1/report", b" " * 65537, content_type="application/json",
                                     headers={"Authorization": "Bearer " + self.token})
        self.assertEqual(oversized.status_code, 413)
        self.assertFalse(Character.objects.exists())

    def test_owner_roster_views_update_and_protect_details(self):
        self.assertContains(self.browser.get("/"), "Waiting for character reports")
        self.post(hp=0, weapon="<training blade>", buffs=["Shield"])
        self.post(name="Cleric")
        detail = f"/characters/{Character.objects.get(name='Blade').pk}"
        with patch("sroster.roster.current_time", return_value=self.now):
            self.assertContains(self.browser.get("/"), "2 of 2 online")
            self.assertContains(self.browser.get("/roster/table"), "0 / —")
            self.assertContains(self.browser.get(detail), "&lt;training blade&gt;")
            self.assertContains(self.browser.get(detail), "Shield")
            self.post(60, xp=90)
            self.assertNotContains(self.browser.get("/roster/table"), "Average")
            self.post(60, name="Cleric", xp=100)
            self.assertContains(self.browser.get("/roster/table"), "Average 15 XP/min")
        with patch("sroster.roster.current_time", return_value=self.now + timedelta(seconds=151)):
            self.assertContains(self.browser.get("/roster/table"), "Stale", count=2)
        self.assertEqual(self.friend_browser.get(detail).status_code, 404)
        self.assertEqual(self.plugin.get(detail).status_code, 401)
        self.assertEqual(self.plugin.get("/roster/table").status_code, 401)

    def test_inventory_is_filtered_and_empty_bags_differ_from_missing_reports(self):
        self.post()
        detail = f"/characters/{Character.objects.get().pk}"
        self.assertContains(self.browser.get(detail), "Waiting for an inventory report")
        self.post(20, inventory=[])
        self.assertContains(self.browser.get(detail), "Bag is empty")
        self.post(40, inventory=[
            {"slot": 22, "name": "Scroll", "quantity": 8, "owner": "private-fixture"},
            {"slot": 13, "name": "Potion", "quantity": -5}, {"slot": 1, "name": "Worn"},
            {"slot": 18, "name": "\ud800"},
        ])
        self.assertEqual(self.members(40)[0]["inventory"], [
            {"slot": 13, "name": "Potion"}, {"slot": 22, "name": "Scroll", "quantity": 8},
        ])
        self.assertContains(self.browser.get(detail), "Potion")
        self.assertNotContains(self.browser.get(detail), "private-fixture")
